import { beforeAll, describe, expect, it } from 'vitest';
import type { PriceStat, StatPrice } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { priceDrawing, priceNote, priceView } from './price.ts';
import { period } from './testing.ts';

const stop = (date: string, pump: string, paid: string | null): StatPrice => ({
	stop_id: date,
	local_date: date,
	pump_price_per_l: pump,
	paid_price_per_l: paid
});
const prices = [
	stop('2026-09-10', '1.899', '1.799'),
	stop('2026-10-02', '1.859', null),
	stop('2026-11-12', '1.919', '1.869'),
	stop('2026-12-05', '1.879', '1.829')
];
const answer = (more: Partial<PriceStat> = {}): PriceStat => ({
	currency: 'CHF',
	fuel_type: 'petrol',
	fuel_type_other: null,
	period: period({ grain: 'entries', compared: null }),
	last: prices[3],
	prices,
	pump: {
		lowest: {
			stop_id: 'a',
			local_date: '2026-10-02',
			price_per_l: '1.859',
			station_name: 'Nordstern'
		},
		highest: { stop_id: 'b', local_date: '2026-11-12', price_per_l: '1.919', station_name: null }
	},
	paid: {
		lowest: { stop_id: 'c', local_date: '2026-09-10', price_per_l: '1.799', station_name: null },
		highest: { stop_id: 'd', local_date: '2026-11-12', price_per_l: '1.869', station_name: null }
	},
	left_out: { free: 0, other_currency: 0, other_fuel: 0 },
	unpaid_stop_count: 1,
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Price per litre"', () => {
	it('gives the last price at the pump with the one paid, and compares nothing', () => {
		const { number, compared } = priceView(answer());
		expect(number).toMatchObject({
			value: '1,879',
			unit: 'CHF/L',
			base: '5. Dez., bezahlt 1,829 CHF/L'
		});
		expect(compared).toBeNull();
		expect(priceView(answer({ last: prices[1] })).number?.base).toBe('2. Okt., nichts bezahlt');
	});

	it('has the lowest and highest of each line, with the day and the station', () => {
		const facts = priceView(answer()).facts.map(({ label, value, more }) => [label, value, more]);
		expect(facts).toEqual([
			['Niedrigster Preis an der Säule', '1,859\u00a0CHF/L', '2. Okt., Nordstern'],
			['Höchster Preis an der Säule', '1,919\u00a0CHF/L', '12. Nov.'],
			['Niedrigster bezahlter Preis', '1,799\u00a0CHF/L', '10. Sept.'],
			['Höchster bezahlter Preis', '1,869\u00a0CHF/L', '12. Nov.']
		]);
		const one = priceView(answer({ pump: {}, paid: {} }));
		expect(one.facts).toEqual([]);
	});

	it('says which fuel and currency the lines are, and what was left out', () => {
		const { notes } = priceView(
			answer({ left_out: { free: 1, other_currency: 2, other_fuel: 0 } })
		);
		expect(notes).toContain(
			'Im Verlauf: Benzin in CHF, wie beim letzten Tankstopp des Zeitraums, der nicht gratis war.'
		);
		expect(notes).toContain('Nicht im Verlauf: 1 Tankstopp gratis. 0 pro Liter ist kein Preis.');
		expect(notes).toContain('Nicht im Verlauf: 2 Tankstopps in einer anderen Währung.');
		expect(notes.some((note) => note.includes('anderen Treibstoff'))).toBe(false);
		expect(notes).toContain(
			'Ohne bezahlten Preis (Gutschein über den ganzen Betrag): 1 Tankstopp. Sie stehen nur auf der Linie der Säule.'
		);
		const other = priceView(answer({ fuel_type: 'other', fuel_type_other: 'E85' }));
		expect(other.notes.some((note) => note.includes('E85 in CHF'))).toBe(true);
	});

	it('says why there is no price at all', () => {
		const none = answer({
			currency: null,
			last: null,
			prices: [],
			unpaid_stop_count: 0,
			fuel_type: null
		});
		expect(priceView(none).missing).toBe('In diesem Zeitraum gibt es keinen Tankstopp.');
		const free = priceView({ ...none, left_out: { free: 3, other_currency: 0, other_fuel: 0 } });
		expect(free.number).toBeNull();
		expect(free.table).toBeNull();
		expect(free.missing).toContain('gratis');
	});

	it('lists both prices, newest first, with a dash where nothing was paid', () => {
		const { table } = priceView(answer());
		expect(table?.columns).toEqual(['Tag', 'Säule', 'Bezahlt']);
		expect(table?.rows.map(({ cells }) => cells)).toEqual([
			['5. Dez.', '1,879', '1,829'],
			['12. Nov.', '1,919', '1,869'],
			['2. Okt.', '1,859', '–'],
			['10. Sept.', '1,899', '1,799']
		]);
		expect(priceNote(answer())).toBe('4 Tankstopps');
	});

	it('draws the pump as a line and the price paid beside it, which stops where nothing was paid', () => {
		const drawing = priceDrawing(answer(), 4);
		expect(drawing.points).toHaveLength(4);
		expect(drawing.line).toHaveLength(1);
		expect(drawing.line[0]).toHaveLength(4);
		expect(drawing.second?.points).toHaveLength(3);
		// One piece of two stops cannot be a line: 12 Nov and 5 Dec join, 10 Sept stands alone.
		expect(drawing.second?.line.map((piece) => piece.length)).toEqual([2]);
		expect(drawing.second?.marks.map((mark) => mark !== null)).toEqual([true, false, true, true]);
		expect(drawing.level).toBeNull();
		const values = drawing.heights.map(({ value }) => value);
		expect(values[0]).toBeLessThanOrEqual(1.799);
		expect(values[values.length - 1]).toBeGreaterThanOrEqual(1.919);
		expect(drawing.key).toEqual({
			point: 'ein Tankstopp',
			line: 'Preis an der Säule',
			second: 'Bezahlter Preis'
		});
		expect(drawing.readings.map(({ value }) => value)).toEqual([
			'Säule 1,899 · bezahlt 1,799',
			'Säule 1,859 · nichts bezahlt',
			'Säule 1,919 · bezahlt 1,869',
			'Säule 1,879 · bezahlt 1,829'
		]);
		expect(drawing.readings[2].spoken).toBe('12. Nov.: Säule 1,919, bezahlt 1,869 CHF/L');
		expect(drawing.spoken).toBe(
			'Preis pro Liter von 4 Tankstopps in CHF/L: an der Säule zwischen 1,859 und 1,919, zuletzt 1,879. Bezahlt zuletzt 1,829.'
		);
	});

	it('draws one line where the price paid was always the one at the pump', () => {
		const alike = answer({
			prices: prices.map((each) => ({ ...each, paid_price_per_l: each.pump_price_per_l }))
		});
		const drawing = priceDrawing(alike, 4);
		expect(drawing.second).toBeUndefined();
		expect(drawing.key.line).toBe('Säule und bezahlt, gleich');
		expect(drawing.key.second).toBeUndefined();
		expect(priceView(alike).notes).toContain(
			'Du hast immer den Preis der Säule bezahlt, darum gibt es nur eine Linie.'
		);
	});

	it('draws a single stop as a point without a line', () => {
		const one = answer({ prices: [prices[0]], last: prices[0] });
		const drawing = priceDrawing(one, 4);
		expect(drawing.points).toHaveLength(1);
		expect(drawing.line).toEqual([]);
		expect(drawing.key.line).toBeUndefined();
		expect(drawing.spoken).toBe('Preis pro Liter von 1 Tankstopp: 1,899 CHF/L.');
		expect(priceView(one).notes.some((note) => note.includes('verbindet nur die Punkte'))).toBe(
			false
		);
		const paid = { ...prices[0], paid_price_per_l: prices[0].pump_price_per_l };
		const same = priceView(answer({ prices: [paid], last: paid, unpaid_stop_count: 0 }));
		expect(same.notes.some((note) => note.includes('nur eine Linie'))).toBe(false);
	});
});
