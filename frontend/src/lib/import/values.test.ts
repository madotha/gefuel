import { describe, expect, it } from 'vitest';
import { formatDecimal } from '#lib/calc/index.ts';
import { currenciesIn, currencyCode, priceIn } from './currencies.ts';
import { dateOrderOf, looksLikeDate, readDate } from './dates.ts';
import { isImperial, namedUses } from './fields.ts';
import { fit, numberText, separatorOf } from './numbers.ts';

describe('numbers', () => {
	it.each([
		["1'234.50", '.', '1234.50'],
		['1.234,50', ',', '1234.50'],
		['1 234,50', ',', '1234.50'],
		['1.859', '.', '1.859'],
		['1.859', ',', '1859'],
		['CHF 78.45', '.', '78.45'],
		['1,749 €/L', ',', '1.749'],
		['78.–', '.', '78'],
		['-0,05', ',', '-0.05'],
		// Not grouped by three: somebody meant something else.
		['1.23,5', ',', null],
		['40 mi', '.', null],
		['12.03.2026', ',', null],
		['voll', null, null]
	] as const)('%s with %s is %s', (text, separator, expected) => {
		expect(numberText(text, separator, false)).toBe(expected);
	});

	it('finds the separator of a column', () => {
		expect(separatorOf(['40,5', '12.345'])).toBe(',');
		expect(separatorOf(["1'234.5", '12'])).toBe('.');
		expect(separatorOf(['1.234.567'])).toBe(',');
		expect(separatorOf(['12.345', '7'])).toBeNull();
		expect(separatorOf(['40,5', '40.5'])).toBe('mixed');
	});

	it('takes "12.345" for kilometres in a distance, else for a decimal, and for nothing in a mixed column', () => {
		expect(numberText('12.345', null, true)).toBe('12345');
		expect(numberText('12.345', null, false)).toBe('12.345');
		expect(numberText('12.345', 'mixed', true)).toBeNull();
		expect(numberText('40,5', 'mixed', false)).toBe('40.5');
	});

	it.each([
		['1.8590000000000002', 3, '1.859', false],
		['48215.00000000001', 1, '48215.0', false],
		['1.8594', 3, '1.859', true],
		['1.85', 3, '1.85', false]
	])('%s in a field with %d decimals is %s', (text, decimals, value, rounded) => {
		const fitted = fit(text, decimals)!;
		expect([formatDecimal(fitted.value), fitted.rounded]).toEqual([value, rounded]);
	});
});

describe('dates', () => {
	it.each([
		['3.4.2026', 'dmy', '2026-04-03'],
		['3/4/26', 'mdy', '2026-03-04'],
		['Mo, 6. April 2026', 'dmy', '2026-04-06'],
		['6-Mär-2026', 'dmy', '2026-03-06'],
		['April 6, 2026', 'dmy', '2026-04-06'],
		['2026-04-06', 'mdy', '2026-04-06'],
		['31.02.2026', 'dmy', null],
		['4.13.2026', 'dmy', null],
		['Saison 2026', 'dmy', null]
	] as const)('%s (%s) is %s', (text, order, expected) => {
		expect(readDate(text, order)?.date ?? null).toBe(expected);
	});

	it.each([
		['3.4.2026 7:05', '07:05:00'],
		['4/3/2026 7:05 pm', '19:05:00'],
		['3.4.2026', null]
	])('the time of %s is %s', (text, expected) => {
		expect(readDate(text, 'dmy')?.time).toBe(expected);
	});

	it('keeps an instant with its offset', () => {
		expect(readDate('2026-04-03T07:05:00+02:00', 'dmy')?.exact).toBe('2026-04-03T07:05:00+02:00');
	});

	it.each([
		[['3/4/2026', '25/4/2026'], 'dmy'],
		[['3/4/2026', '4/25/2026'], 'mdy'],
		[['3/4/2026', '5/6/2026'], 'ask'],
		[['4/4/2026'], 'dmy'],
		[['3.4.2026'], 'dmy'],
		[['25/4/2026', '4/25/2026'], 'mixed']
	])('the order of %j is %s', (texts, expected) => {
		expect(dateOrderOf(texts)).toBe(expected);
	});

	it.each([
		['31.02.2026', true],
		['1.13.2026', true],
		['Saison 2026', false],
		['2025/26', false],
		['Mittel', false],
		['1.1.2026 - 31.12.2026', false]
	])('%s was meant as a day: %s', (text, expected) => {
		expect(looksLikeDate(text)).toBe(expected);
	});
});

describe('currencies', () => {
	it.each([
		['eur', 'EUR'],
		['€', 'EUR'],
		['Fr.', 'CHF'],
		['XQZ', null],
		['Migros', null],
		// What every plain object has.
		['constructor', null],
		['__proto__', null]
	])('%s is %s', (text, expected) => {
		expect(currencyCode(text)).toBe(expected);
	});

	it('finds them in a note, but not in words', () => {
		expect(currenciesIn('Im Urlaub, 52.10 EUR, 1.749 €/L')).toEqual(['EUR']);
		expect(currenciesIn('ALL good, europaweit, Frau')).toEqual([]);
	});

	it.each([
		['Ferien: 1,749 EUR/L, Karte', { currency: 'EUR', price: '1.749' }],
		['38.50 CZK / Liter', { currency: 'CZK', price: '38.50' }],
		['1.749 EUR/L statt 1.799 EUR/L', null],
		['52.10 EUR bezahlt', null]
	])('the price in "%s"', (note, expected) => {
		expect(priceIn(note)).toEqual(expected);
	});
});

describe('names of columns', () => {
	it.each([
		['Kilometerstand (km)', 'odometer'],
		['Zaehlerstand', 'odometer'],
		['Kilometrstand', 'odometer'],
		['Gefahrene km', 'trip_a'],
		['Trip B', 'trip_b'],
		['Getankte Liter', 'volume'],
		['CHF/L', 'price_per_l'],
		['Rabatt CHF/L', 'coupon_per_l'],
		['Preis nach Rabatt CHF/L', 'calculated'],
		['L/100km', 'calculated'],
		['Rundung', 'calculated'],
		['Total', 'paid'],
		['Tankstelle', 'station'],
		['Reifendruck', undefined]
	])('%s is %s', (header, expected) => {
		expect(namedUses(header, 'fuel_stop')[0]?.use).toBe(expected);
	});

	it.each([
		['Miles', true],
		['Distance (mi)', true],
		['MPG', true],
		['Kilometer', false],
		['Mittel', false]
	])('%s is imperial: %s', (header, expected) => {
		expect(isImperial(header)).toBe(expected);
	});
});
