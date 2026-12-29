import { beforeAll, describe, expect, it } from 'vitest';
import type { StopStat } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { stopsBars, stopsChartLabel, stopsView } from './stops.ts';
import { bucket, period, totals } from './testing.ts';

const median = (value: string | null, count: number) => ({ value, count });
const answer = (more: Partial<StopStat> = {}): StopStat => ({
	currency: 'CHF',
	period: period(),
	totals: totals({ stop_count: 14, volume_l: '512.4' }),
	compared: totals({ stop_count: 12 }),
	days_between: median('26.5', 13),
	litres_per_stop: median('36.45', 14),
	km_per_tank: median('612', 12),
	stops_after_missing: 0,
	buckets: [
		bucket('2026-01', 2, '120.00'),
		bucket('2026-02', 0, '0.00'),
		bucket('2026-03', 1, '58.00', 'running')
	],
	entries: [],
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Fuel stops"', () => {
	it('counts the stops, and puts the count of the span before beside it, without words', () => {
		const { number, compared } = stopsView(answer());
		expect(number).toMatchObject({ value: '14', unit: 'Tankstopps', base: '512,4\u00a0L getankt' });
		expect(compared).toMatchObject({ value: '12' });
		expect(compared?.words).toBeUndefined();
		expect(stopsView(answer({ totals: totals({ stop_count: 1 }) })).number?.unit).toBe('Tankstopp');
	});

	it('gives the three middle values as they come, rounded only for the screen', () => {
		const facts = stopsView(answer()).facts.map(({ label, value, more }) => [label, value, more]);
		expect(facts).toEqual([
			['Tage zwischen zwei Tankstopps', '26,5 Tage', 'Mitte aus 13 Werten'],
			['Liter pro Tankstopp', '36,5\u00a0L', 'Mitte aus 14 Werten'],
			['Strecke pro Tank', '612\u00a0km', 'Mitte aus 12 Werten']
		]);
		const whole = stopsView(answer({ days_between: median('1', 5) })).facts[0].value;
		expect(whole).toBe('1 Tag');
	});

	it('says why there is no middle value instead of a number', () => {
		const view = stopsView(
			answer({
				totals: totals({ stop_count: 2 }),
				days_between: median(null, 2),
				litres_per_stop: median(null, 2),
				km_per_tank: median(null, 0)
			})
		);
		expect(view.facts.map(({ value }) => value)).toEqual(['–', '–', '–']);
		for (const { more } of view.facts) expect(more).toBe('Braucht drei Tankstopps im Zeitraum.');
		expect(view.notes.some((note) => note.startsWith('Angegeben ist die Mitte'))).toBe(false);

		// Enough stops, but one is missing before each; or no two readings in a row.
		const reasons = (daysBetween: ReturnType<typeof median>) =>
			stopsView(answer({ days_between: daysBetween, km_per_tank: median(null, 0) })).facts.map(
				({ more }) => more
			);
		const missing = 'Zwischen diesen Tankstopps fehlt jedes Mal einer.';
		expect(reasons(median(null, 0))).toEqual([missing, 'Mitte aus 14 Werten', missing]);
		expect(reasons(median('26.5', 13))[2]).toBe(
			'Nirgends haben zwei Tankstopps nacheinander einen Kilometerstand und eine Strecke dazwischen.'
		);
	});

	it('speaks of one value as one', () => {
		const { facts } = stopsView(answer({ km_per_tank: median('612', 1) }));
		expect(facts[2]).toMatchObject({ value: '612\u00a0km', more: 'aus 1 Wert' });
	});

	it('counts the months and years of the table, one as one', () => {
		const hint = (grain: 'months' | 'years', ...keys: string[]) =>
			stopsView(
				answer({ period: period({ grain }), buckets: keys.map((key) => bucket(key, 1, '9.00')) })
			).table?.hint;
		expect(hint('months', '2026-01')).toBe('1 Monat');
		expect(hint('months', '2026-01', '2026-02')).toBe('2 Monate');
		expect(hint('years', '2026')).toBe('1 Jahr');
		expect(hint('years', '2025', '2026')).toBe('2 Jahre');
	});

	it('never says range, and counts the stops after a missing one', () => {
		const { notes } = stopsView(answer({ stops_after_missing: 2 }));
		expect(notes.join(' ')).not.toMatch(/Reichweite/);
		expect(notes.some((note) => note.startsWith('Die Strecke pro Tank zeigt, wie du tankst'))).toBe(
			true
		);
		expect(notes.some((note) => note.startsWith('2 Tankstopps folgen auf einen fehlenden'))).toBe(
			true
		);
		expect(
			stopsView(answer({ stops_after_missing: 1 })).notes.some((note) =>
				note.startsWith('1 Tankstopp folgt')
			)
		).toBe(true);
	});

	it('has the stops of each month as bars, and the litres of each stop for 3 months', () => {
		const bars = stopsBars(answer(), true);
		expect(bars.map(({ parts }) => parts)).toEqual([[2], [0], [1]]);
		expect(bars[0].reading).toMatchObject({ day: 'Januar 2026', value: '2 Tankstopps' });
		expect(bars[2].reading?.value).toBe('1 Tankstopp');
		expect(stopsChartLabel(answer())).toBe('Tankstopps pro Monat');
		const view = stopsView(answer());
		expect(view.table?.columns).toEqual(['Monat', 'Tankstopps', 'Liter']);
		expect(view.table?.rows.map(({ cells }) => cells[1])).toEqual(['1', '0', '2']);

		const short = answer({
			period: period({ name: '3m', grain: 'entries' }),
			buckets: [],
			entries: [{ stop_id: 'a', local_date: '2026-12-05', volume_l: '38.5', paid_total: '66.40' }]
		});
		expect(stopsChartLabel(short)).toBe('Liter pro Tankstopp');
		expect(stopsBars(short, false)[0]).toMatchObject({ name: '5', parts: [38.5] });
		expect(stopsView(short).table?.rows[0].cells).toEqual(['5. Dez.', '38,5', '66,40']);
	});

	it('has no number before the first stop', () => {
		const view = stopsView(answer({ totals: null, compared: null, buckets: [] }));
		expect(view.number).toBeNull();
		expect(view.facts).toEqual([]);
		expect(view.table).toBeNull();
	});
});
