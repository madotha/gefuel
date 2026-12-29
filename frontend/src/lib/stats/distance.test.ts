import { beforeAll, describe, expect, it } from 'vitest';
import type { DistanceStat } from '#lib/api/client.ts';
import { getLocale, overwriteGetLocale, setLocale } from '#lib/paraglide/runtime.js';
import { distanceBars, distanceChartLabel, distanceView, roughKm } from './distance.ts';
import { period } from './testing.ts';

type Bucket = DistanceStat['buckets'][number];
const quarter = (
	key: string,
	driven: string | null,
	from: string,
	state: Bucket['state'] = 'over'
): Bucket => ({
	key,
	driven_km: driven,
	way_count: driven === null ? 0 : 2,
	from,
	to: from,
	state
});

const answer = (more: Partial<DistanceStat> = {}): DistanceStat => ({
	period: period({ grain: 'quarters' }),
	totals: {
		driven_km: '7812.4',
		way_count: 12,
		from: '2025-12-12',
		to: '2026-12-20',
		km_per_day: '20.9'
	},
	compared_km: '9100',
	buckets: [
		quarter('2025-Q4', '0', '2025-12-28'),
		quarter('2026-Q1', '2300', '2026-01-01'),
		quarter('2026-Q2', null, '2026-04-01'),
		quarter('2026-Q3', '3900', '2026-07-01'),
		quarter('2026-Q4', '1612.4', '2026-10-01', 'running')
	],
	entries: [],
	stops_without_reading: 0,
	first_reading: '2023-02-01',
	year_estimate: null,
	archive_km: null,
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Kilometres"', () => {
	it('gives the kilometres with the two readings they lie between, and those of the span before without words', () => {
		const { number, compared } = distanceView(answer());
		expect(number).toEqual({
			label: 'Gefahren',
			value: expect.stringMatching(/^7.?812$/),
			unit: 'km',
			base: 'vom 12. Dez. 2025 bis 20. Dez. 2026, nach Kilometerstand'
		});
		expect(compared?.value).toMatch(/^9.?100 km$/);
		expect(compared?.words).toBeUndefined();
		// Bought with a full tank, on a day nobody entered.
		const bought = answer();
		expect(
			distanceView({ ...bought, totals: { ...bought.totals!, from: null } }).number?.base
		).toBe('vom Kauf bis 20. Dez. 2026, nach Kilometerstand');
	});

	it('shows a quarter nobody knows as a gap, and one without a kilometre as 0', () => {
		const bars = distanceBars(answer(), true);
		expect(bars.map(({ parts, gap }) => [parts[0], gap === true])).toEqual([
			[0, false],
			[2300, false],
			[0, true],
			[3900, false],
			[1612.4, false]
		]);
		expect(bars[0].reading?.value).toBe('0\u00a0km');
		expect(bars[2].reading?.spoken).toBe('2. Quartal 2026: nicht bekannt');
		const view = distanceView(answer());
		expect(view.table?.rows.map(({ cells }) => cells[1])[2]).toBe('–');
		expect(view.table?.hint).toBe('5 Quartale');
		expect(view.notes.some((note) => note.startsWith('Ein Strich heißt nicht 0 km'))).toBe(true);
		const known = answer({ buckets: [quarter('2026-Q1', '2300', '2026-01-01')] });
		expect(distanceView(known).notes.some((note) => note.startsWith('Ein Strich'))).toBe(false);
	});

	it('names a quarter in whole words to be read, and shortly below its bar', () => {
		const bars = distanceBars(answer(), false);
		expect(bars.map(({ name }) => name)).toEqual([
			'Q4 ’25',
			'Q1 ’26',
			'Q2 ’26',
			'Q3 ’26',
			'Q4 ’26'
		]);
		expect(bars[0].reading?.day).toBe('4. Quartal 2025');
		expect(bars[4].reading?.day).toBe('4. Quartal 2026 bisher');
		// Inside one year the year says nothing.
		const year = answer({ buckets: answer().buckets.slice(1) });
		expect(distanceBars(year, false)[0].name).toBe('Q1');
	});

	it('does so in English, too', () => {
		const german = getLocale;
		overwriteGetLocale(() => 'en');
		expect(distanceBars(answer(), false).map(({ reading }) => reading?.day)).toEqual([
			'4th quarter 2025',
			'1st quarter 2026',
			'2nd quarter 2026',
			'3rd quarter 2026',
			'4th quarter 2026 so far'
		]);
		overwriteGetLocale(german);
	});

	it('says from which day a cut quarter counts, only where there are readings before it', () => {
		const cut = (more: Partial<DistanceStat>) =>
			distanceView(answer(more)).notes.filter((note) => note.includes('angeschnitten'));
		expect(cut({})).toEqual([
			'Das erste Quartal ist angeschnitten: Es zählt erst ab dem 28. Dez. 2025.'
		]);
		expect(cut({ first_reading: '2025-12-29' })).toEqual([]);
		expect(cut({ buckets: answer().buckets.slice(1) })).toEqual([]);
	});

	it('calls the year an estimate and says from which readings it comes', () => {
		const { facts } = distanceView(
			answer({
				year_estimate: {
					driven_km: '8147',
					from_readings: { from: '2026-10-02', to: '2026-12-20' }
				}
			})
		);
		expect(facts[1]).toEqual({
			label: 'Ein Jahr im jetzigen Tempo',
			value: expect.stringMatching(/^etwa 8.?100\u00a0km$/),
			more: 'Schätzung aus den Kilometerständen vom 2. Okt. 2026 und 20. Dez. 2026'
		});
		expect(distanceView(answer()).facts).toHaveLength(1);
	});

	it('has the estimate beside this year, not beside one that is over', () => {
		const year_estimate = {
			driven_km: '8100',
			from_readings: { from: '2026-09-02', to: '2026-12-20' }
		};
		const facts = (year: number) =>
			distanceView(
				answer({
					year_estimate,
					period: period({ grain: 'quarters', name: null, year, today: '2026-12-28' })
				})
			).facts;
		expect(facts(2026)).toHaveLength(2);
		expect(facts(2025)).toHaveLength(1);
	});

	it.each([
		['5', '10'],
		['994', '990'],
		['996', '1000'],
		['10449', '10400'],
		['10450', '10500'],
		['99960', '100000'],
		['123499', '123000']
	])('rounds an estimate of %s km to %s', (exact, rough) => {
		expect(roughKm(exact)?.replace(/\D/g, '')).toBe(rough);
	});

	it('leaves an estimate out that would be about 0 km', () => {
		expect(roughKm('4')).toBeNull();
		const year_estimate = {
			driven_km: '4',
			from_readings: { from: '2026-09-02', to: '2026-12-20' }
		};
		expect(distanceView(answer({ year_estimate })).facts).toHaveLength(1);
	});

	it('shows a decimal in the whole table when one way has it, so that it adds up', () => {
		const cells = (buckets: Bucket[]) =>
			distanceView(answer({ buckets })).table?.rows.map((row) => row.cells[1]);
		const [, first, gap, third, last] = answer().buckets;
		expect(cells([first, gap, last])).toEqual([
			expect.stringMatching(/^1.?612[.,]4$/),
			'–',
			expect.stringMatching(/^2.?300[.,]0$/)
		]);
		expect(cells([first, third])).toEqual([
			expect.stringMatching(/^3.?900$/),
			expect.stringMatching(/^2.?300$/)
		]);
	});

	it('claims nothing about the time before a purchase without a date', () => {
		const inside = answer({ first_reading: '2026-02-01' });
		const claims = (from: DistanceStat) =>
			distanceView(from).notes.filter((note) => note.includes('gibt es keinen Kilometerstand'));
		expect(claims(inside)).toEqual(['Vor dem 1. Feb. 2026 gibt es keinen Kilometerstand.']);
		expect(claims({ ...inside, first_reading: null })).toEqual([]);
	});

	it('has the way up to the archive as a line of its own, and none of 0 km', () => {
		const labels = (archive_km: string) =>
			distanceView(answer({ archive_km })).facts.map(({ label, value }) => [label, value]);
		expect(labels('200')).toContainEqual([
			'Seit dem letzten Kilometerstand beim Tanken',
			'200\u00a0km'
		]);
		expect(labels('0')).toHaveLength(1);
		// Beside a period without a number it would stand alone.
		expect(distanceView(answer({ archive_km: '200', totals: null })).facts).toEqual([]);
	});

	it('counts the stops without a reading, one as one', () => {
		const notes = (count: number) =>
			distanceView(answer({ stops_without_reading: count })).notes.join(' ');
		expect(notes(1)).toContain('1 Tankstopp hat keinen Kilometerstand.');
		expect(notes(3)).toContain('3 Tankstopps haben keinen Kilometerstand.');
		expect(notes(0)).not.toContain('keinen Kilometerstand');
	});

	it('has the single ways for 3 months', () => {
		const short = answer({
			period: period({ name: '3m', grain: 'entries' }),
			buckets: [],
			entries: [{ stop_id: 'a', start_stop_id: null, local_date: '2026-12-05', driven_km: '612.6' }]
		});
		expect(distanceChartLabel(short)).toBe('Kilometer bis zum Tankstopp');
		expect(distanceBars(short, false)[0]).toMatchObject({ name: '5', parts: [612.6] });
		expect(distanceView(short).table).toMatchObject({
			hint: '1 Strecke',
			rows: [{ cells: ['5. Dez.', expect.stringMatching(/^612[.,]6$/)] }]
		});
	});

	it('has no number, no comparison and no table when no way ends in the period', () => {
		const view = distanceView(
			answer({
				totals: null,
				compared_km: '9100',
				buckets: [quarter('2026-Q4', null, '2026-10-01', 'running')]
			})
		);
		expect(view).toMatchObject({ number: null, compared: null, table: null, facts: [] });
		expect(view.missing).toContain('keine zwei Kilometerstände');
		// Without a chart there is no dash to explain.
		expect(view.notes.some((note) => note.startsWith('Ein Strich'))).toBe(false);
	});
});
