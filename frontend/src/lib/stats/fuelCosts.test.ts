import { beforeAll, describe, expect, it } from 'vitest';
import type { FuelCostStat } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { costsBars, costsChartLabel, fuelCostsView } from './fuelCosts.ts';
import { bucket, period, totals } from './testing.ts';

const answer = (more: Partial<FuelCostStat> = {}): FuelCostStat => ({
	currency: 'CHF',
	period: period(),
	totals: totals(),
	compared: totals({ paid_total: '801.00', stop_count: 12, cost_per_100km: '11.80' }),
	cost_per_100km_verdict: 'less',
	month_count: 13,
	per_month: '68.05',
	buckets: [
		bucket('2025-12', 1, '60.00'),
		bucket('2026-01', 2, '120.00'),
		bucket('2026-02', 0, '0.00'),
		bucket('2026-03', 1, '58.00', 'running')
	],
	entries: [],
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Fuel costs"', () => {
	it('shows what was paid with its base, and the sum of the span before without words', () => {
		const { number, compared } = fuelCostsView(answer());
		expect(number).toMatchObject({
			value: '884,60',
			unit: 'CHF',
			base: 'aus 14 Tankstopps, 512,4\u00a0L'
		});
		// Money is never given a verdict.
		expect(compared).toMatchObject({ value: '801,00 CHF' });
		expect(compared?.words).toBeUndefined();
	});

	it('compares no sum where logging began inside the span before', () => {
		const logged = period({ stops: { from: '2025-06-01', to: '2026-12-20' } });
		expect(fuelCostsView(answer({ period: logged })).compared).toBeNull();
	});

	it('says the words of the server for the cost per 100 km, with the base', () => {
		const [per100, perMonth, price] = fuelCostsView(answer()).facts;
		expect(per100.label).toBe('Tanken pro 100 km');
		expect(per100.value).toBe('11,34\u00a0CHF/100\u00a0km');
		expect(per100.more).toBe(
			'aus 13 Abschnitten, 7.800 km\n12 Monate davor: 11,80 CHF/100\u00a0km · 0,46 weniger'
		);
		expect(perMonth).toMatchObject({ value: '68,05\u00a0CHF', more: 'aus 13 Monaten' });
		expect(price.value).toBe('1,726\u00a0CHF/L');
		const little = fuelCostsView(answer({ cost_per_100km_verdict: 'too_little' })).facts[0];
		expect(little.more).toMatch(/12 Monate davor: 11,80 CHF\/100.km$/);
	});

	it('leaves out what cannot be proven, and counts what has no payment', () => {
		const short = answer({
			per_month: null,
			totals: totals({ cost_per_100km: null, unpaid_stop_count: 2, paid_price_per_l: '1.700' })
		});
		const view = fuelCostsView(short);
		expect(view.facts.map(({ label }) => label)).toEqual(['Mittlerer Preis pro Liter']);
		expect(view.facts[0].more).toBe('Ohne Zahlung nicht gezählt: 2');
		expect(
			view.notes.some((note) => note.startsWith('Ohne Zahlung (gratis oder Gutschein): 2'))
		).toBe(true);
	});

	it('has no number before the first stop', () => {
		const view = fuelCostsView(answer({ totals: null, compared: null, buckets: [] }));
		expect(view.number).toBeNull();
		expect(view.compared).toBeNull();
		expect(view.missing).toBe('In diesem Zeitraum gibt es keinen Tankstopp.');
		expect(view.table).toBeNull();
	});

	it('draws each month from the first one that was logged, and nothing to read for what is still to come', () => {
		const start = bucket('2026-01', 0, '0.00', 'before_first');
		const ahead = bucket('2026-12', 0, '0.00', 'ahead');
		const found = answer({
			buckets: [
				start,
				bucket('2026-02', 2, '120.00'),
				bucket('2026-03', 0, '0.00', 'running'),
				ahead
			]
		});
		const bars = costsBars(found, true);
		expect(bars.map(({ name }) => name)).toEqual(['Feb', 'Mär', 'Dez']);
		expect(bars.map(({ reading }) => reading?.value ?? null)).toEqual([
			'120,00 CHF',
			'0,00 CHF',
			null
		]);
		expect(bars[2].parts).toEqual([0]);
		expect(bars[1].reading?.day).toBe('März 2026 bisher');
		const view = fuelCostsView(found);
		// The table leaves out the month before the first stop and the one to come, newest first.
		expect(view.table?.rows.map(({ cells }) => cells[0])).toEqual([
			'März 2026 bisher',
			'Februar 2026'
		]);
	});

	it('shows nothing after the archive of the vehicle', () => {
		const found = answer({
			buckets: [
				bucket('2026-08', 1, '60.00'),
				bucket('2026-09', 1, '50.00'),
				bucket('2026-10', 0, '0.00', 'after_archive')
			]
		});
		expect(costsBars(found, true).map(({ reading }) => reading?.day ?? null)).toEqual([
			'August 2026',
			'September 2026',
			null
		]);
		expect(fuelCostsView(found).table?.rows).toHaveLength(2);
	});

	it('says that the first month is cut only where it is', () => {
		const first = { ...bucket('2025-12', 1, '60.00'), from: '2025-12-28', to: '2025-12-31' };
		const cut = (more: Partial<FuelCostStat>) =>
			fuelCostsView(
				answer({ buckets: [first, bucket('2026-01', 1, '9.00', 'running')], ...more })
			).notes.filter((note) => note.includes('angeschnitten'));
		expect(cut({})).toEqual([
			'Der erste Monat ist angeschnitten: Er zählt erst ab dem 28. Dez. 2025.'
		]);
		// Nothing was logged before; a whole month; a month before the first stop; "All", which begins with the first stop.
		const since = (from: string) => period({ stops: { from, to: '2026-12-20' } });
		expect(cut({ period: since('2025-12-28') })).toEqual([]);
		expect(cut({ buckets: [{ ...first, from: '2025-12-01' }] })).toEqual([]);
		expect(
			cut({ buckets: [{ ...first, state: 'before_first' }], period: since('2026-01-05') })
		).toEqual([]);
	});

	it('says where the chart begins late', () => {
		const found = answer({
			buckets: [
				bucket('2026-11', 0, '0.00', 'before_first'),
				bucket('2026-12', 1, '60.00', 'running')
			]
		});
		const { notes } = fuelCostsView(found);
		expect(notes).toContain(
			'Vor dem 1. Feb. 2023 ist nichts erfasst. Die Grafik beginnt erst dort.'
		);
		expect(notes.some((note) => note.startsWith('Das Geld pro Monat schwankt'))).toBe(true);
		// Within one calendar year the names of the months are clear; over two the page says where the bars begin and end.
		expect(notes.some((note) => note.startsWith('Die Balken gehen von'))).toBe(false);
		const years = answer({
			period: period({ name: 'all', compared: null }),
			buckets: [
				bucket('2025-11', 1, '60.00'),
				bucket('2026-02', 1, '50.00'),
				bucket('2026-03', 0, '0.00', 'ahead')
			]
		});
		expect(fuelCostsView(years).notes).toContain(
			'Die Balken gehen von November 2025 bis Februar 2026.'
		);
	});

	it('shows each stop for 3 months, with its day, and years by two digits from seven on', () => {
		const stops = answer({
			period: period({ name: '3m', grain: 'entries' }),
			buckets: [],
			entries: [
				{ stop_id: 'a', local_date: '2026-11-03', volume_l: '40', paid_total: '70.00' },
				{ stop_id: 'b', local_date: '2026-12-05', volume_l: '38.5', paid_total: '66.40' }
			]
		});
		expect(costsChartLabel(stops)).toBe('Bezahlt pro Tankstopp');
		const bars = costsBars(stops, false);
		expect(bars.map(({ name }) => name)).toEqual(['3', '5']);
		expect(bars[1].reading).toMatchObject({ day: '5. Dez.', value: '66,40 CHF' });
		expect(fuelCostsView(stops).table?.rows[0].cells).toEqual(['5. Dez.', '38,5', '66,40']);
		expect(fuelCostsView(stops).notes.some((note) => note.includes('angeschnitten'))).toBe(false);

		const years = answer({
			period: period({ name: 'all', grain: 'years', compared: null }),
			buckets: ['2018', '2019', '2020', '2021', '2022', '2023', '2024'].map((year) =>
				bucket(year, 3, '200.00')
			)
		});
		expect(costsBars(years, false).map(({ name }) => name)).toEqual([
			'’18',
			'’19',
			'’20',
			'’21',
			'’22',
			'’23',
			'’24'
		]);
		expect(
			costsBars(
				answer({
					period: period({ name: 'all', grain: 'years' }),
					buckets: [bucket('2025', 1, '9.00'), bucket('2026', 1, '9.00', 'running')]
				}),
				false
			)[1].reading?.day
		).toBe('2026 bisher');
	});
});
