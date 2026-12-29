import { beforeAll, describe, expect, it } from 'vitest';
import type { SavingsStat } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { savingsBars, savingsChartLabel, savingsView } from './savings.ts';
import { period } from './testing.ts';

type Sum = NonNullable<SavingsStat['totals']>;
const sum = (more: Partial<Sum> = {}): Sum => ({
	stop_count: 14,
	paid_total: '884.60',
	pump_total: '1000.00',
	saved_total: '115.40',
	saved_percent: '11.5',
	discount_total: '31.42',
	discount_stop_count: 6,
	rest_total: '83.98',
	rest_stop_count: 4,
	voucher_total: '84.00',
	...more
});
const month = (key: string, saved: string, discount: string, rest: string) => ({
	...sum({ saved_total: saved, discount_total: discount, rest_total: rest }),
	key,
	from: `${key}-01`,
	to: `${key}-28`,
	state: 'over' as const
});
const answer = (more: Partial<SavingsStat> = {}): SavingsStat => ({
	currency: 'CHF',
	possible: true,
	period: period(),
	totals: sum(),
	compared: sum({ saved_total: '40.00' }),
	buckets: [month('2026-01', '4.02', '4.00', '0.02'), month('2026-02', '-0.02', '0.00', '-0.02')],
	entries: [],
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Saved"', () => {
	it('gives the sum with its share of the price at the pump, and that of the span before without words', () => {
		const { number, compared } = savingsView(answer());
		expect(number).toMatchObject({ label: 'Gespart', value: '115,40', unit: 'CHF' });
		expect(number?.base).toMatch(/^11,5 % von 1.?000,00\u00a0CHF an der Säule$/);
		expect(compared).toMatchObject({ value: '40,00 CHF' });
		expect(compared?.words).toBeUndefined();
	});

	it('keeps discount, voucher and the rest apart, and together they are the sum', () => {
		const facts = savingsView(answer()).facts.map(({ label, value }) => [label, value]);
		expect(facts.slice(0, 3)).toEqual([
			['Durch Rabatt', '31,42\u00a0CHF'],
			['Durch Gutscheine', '84,00\u00a0CHF'],
			// 83.98 less the 84.00 of the voucher.
			['Durch Rundung und anderes', '-0,02\u00a0CHF']
		]);
		const without = savingsView(
			answer({ totals: sum({ voucher_total: '0.00', rest_total: '0.00' }) })
		);
		expect(without.facts.map(({ label }) => label)).toEqual([
			'Durch Rabatt',
			'Durch Rundung und anderes',
			'Bezahlt'
		]);
		expect(without.notes.join(' ')).not.toContain('Mit Minus');
	});

	it('has bars that may lie below zero, and says all three amounts', () => {
		const bars = savingsBars(answer(), true);
		expect(bars.map(({ parts }) => parts)).toEqual([[4.02], [-0.02]]);
		expect(bars[0].reading?.spoken).toBe('Januar 2026: 4,02 CHF, Rabatt 4,00, anderes 0,02');
		expect(savingsChartLabel(answer())).toBe('Gespart pro Monat');
		expect(savingsView(answer()).table?.rows[1].cells).toEqual([
			'Januar 2026',
			'4,02',
			'4,00',
			'0,02'
		]);
	});

	it('adds the two parts of a stop exactly', () => {
		const short = answer({
			period: period({ name: '3m', grain: 'entries' }),
			buckets: [],
			entries: [
				{
					stop_id: 'a',
					local_date: '2026-12-05',
					discount: '0.10',
					rest: '0.20',
					paid_total: '60.00'
				}
			]
		});
		expect(savingsBars(short, false)[0]).toMatchObject({ name: '5', parts: [0.3] });
		expect(savingsView(short).table?.rows[0].cells).toEqual(['5. Dez.', '0,30', '0,10', '0,20']);
	});

	it('is not offered for a vehicle that never saved anything; a year without savings is', () => {
		expect(savingsView(answer({ possible: false })).notOffered?.text).toContain('Rabatt');
		const none = savingsView(
			answer({ totals: sum({ saved_total: '0.00', saved_percent: '0.0', pump_total: '884.60' }) })
		);
		expect(none.notOffered).toBeUndefined();
		expect(none.number?.value).toBe('0,00');
	});

	it('judges nothing', () => {
		const { notes, facts } = savingsView(answer());
		expect(JSON.stringify([notes, facts])).not.toMatch(/\b(gut|schlecht|leider|super|lohnt)\b/i);
	});
});
