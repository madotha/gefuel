import { beforeAll, describe, expect, it } from 'vitest';
import type { ConsumptionStat, StatStretch } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { consumptionDrawing, consumptionView } from './consumption.ts';

const today = '2026-12-28';
const stretch = (
	date: string,
	value: string,
	line: string | null = null,
	km = '600'
): StatStretch => ({
	stop_id: date,
	start_stop_id: null,
	local_date: date,
	distance_km: km,
	volume_l: '36.5',
	l_per_100km: value,
	line_l_per_100km: line
});
const totals = (count: number, value: string | null, km = '3000') => ({
	stop_count: count + 1,
	volume_l: '200',
	paid_total: '340.00',
	paid_price_per_l: '1.700',
	unpaid_stop_count: 0,
	segment_count: count,
	distance_km: km,
	l_per_100km: value,
	cost_per_100km: value && '10.20'
});
const five = [
	stretch('2026-01-20', '6.40', '6.31'),
	stretch('2026-02-15', '6.62', '6.42'),
	stretch('2026-05-03', '5.71', '6.20'),
	stretch('2026-06-10', '5.43', '5.90', '712'),
	stretch('2026-06-28', '6.05', '5.74')
];
const nothing = { segment_count: 0, distance_km: '0', l_per_100km: null };
const answer = (more: Partial<ConsumptionStat> = {}): ConsumptionStat => ({
	currency: 'CHF',
	period: {
		name: '12m',
		year: null,
		today,
		span: { from: '2025-12-28', to: today },
		compared: { from: '2024-12-28', to: '2025-12-27' },
		running: false,
		grain: 'months',
		stops: { from: '2023-02-01', to: '2026-12-20' },
		years: [2026, 2025]
	},
	totals: totals(five.length, '6.02', '14080'),
	compared: totals(9, '6.24'),
	verdict: 'less',
	buckets: [],
	stretches: five,
	lowest: five[3],
	highest: five[1],
	summer: { segment_count: 3, distance_km: '1912', l_per_100km: '5.72' },
	winter: nothing,
	not_measured: [],
	stops_before_first: 0,
	stops_open: 0,
	...more
});
const bucket = (
	year: string,
	count: number,
	value: string | null,
	state: ConsumptionStat['buckets'][number]['state'] = 'over'
) => ({
	...totals(count, value, count === 0 ? '0' : '9000'),
	key: year,
	from: `${year}-01-01`,
	to: state === 'running' ? today : `${year}-12-31`,
	state
});
const years = answer({
	period: {
		...answer().period,
		name: 'all',
		grain: 'years',
		span: { from: '2024-01-01', to: today },
		compared: null
	},
	compared: null,
	verdict: null,
	buckets: [
		// One stop in December, and nothing measured yet.
		bucket('2023', 0, null),
		bucket('2024', 2, '6.51'),
		bucket('2025', 0, null),
		bucket('2026', 5, '6.02', 'running')
	],
	stretches: [stretch('2024-03-01', '6.50'), stretch('2024-07-01', '6.52'), ...five]
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Consumption"', () => {
	it('shows the number with its base, and the difference to the span before', () => {
		const { number, compared } = consumptionView(answer());
		expect(number).toMatchObject({ value: '6,0', base: 'aus 5 Abschnitten, 14.080 km' });
		expect(compared).toMatchObject({ value: '6,2', words: '0,2 weniger' });
	});

	it('says what is missing instead of a number', () => {
		const without = (more: Partial<ConsumptionStat>) =>
			consumptionView(
				answer({ stretches: [], lowest: null, highest: null, compared: null, ...more })
			);
		const first = without({ totals: totals(0, null, '0'), stops_before_first: 1 });
		expect(first.number).toBeNull();
		expect(first.table).toBeNull();
		expect(first.missing).toContain('zwei volle Tanks');
		expect(without({ totals: totals(0, null, '0') }).missing).toContain(
			'keinen zweiten vollen Tank'
		);
		expect(without({ totals: null }).missing).toBe('In diesem Zeitraum gibt es keinen Tankstopp.');
	});

	it('has the halves of the year only side by side, and the two ends with their distance', () => {
		const facts = (more: Partial<ConsumptionStat> = {}) =>
			consumptionView(answer(more)).facts.map(({ label, value, more }) => [label, value, more]);
		const ends = [
			['Niedrigster Abschnitt', '5,4 L/100\u00a0km', '712 km, 10. Juni'],
			['Höchster Abschnitt', '6,6 L/100\u00a0km', '600 km, 15. Feb.']
		];
		expect(facts()).toEqual(ends);
		const winter = { segment_count: 3, distance_km: '1800', l_per_100km: '6.31' };
		expect(facts({ winter })).toEqual([
			['April bis September', '5,7 L/100\u00a0km', undefined],
			['Oktober bis März', '6,3 L/100\u00a0km', undefined],
			...ends
		]);
		expect(facts({ lowest: null, highest: null })).toEqual([]);
	});

	it('says what does not count, and why', () => {
		const left = (reason: 'missed_stop' | 'no_distance', count: number) =>
			Array.from({ length: count }, (_, index) => ({
				stop_id: `${reason}${index}`,
				local_date: '2026-03-01',
				distance_km: '400',
				reason
			}));
		const notes = (more: Partial<ConsumptionStat>) =>
			consumptionView(answer(more)).notes.join('\n');
		expect(notes({})).not.toMatch(/zähl/);
		expect(notes({ not_measured: left('missed_stop', 1) })).toMatch(/^1 Abschnitt .* fehlt/m);
		expect(notes({ not_measured: left('missed_stop', 2) })).toMatch(/^2 Abschnitte .* fehlen/m);
		expect(notes({ not_measured: left('no_distance', 1) })).toMatch(
			/^1 Abschnitt .* nichts gefahren/m
		);
		expect(notes({ stops_open: 2 })).toMatch(/^2 Tankstopps seit dem letzten vollen Tank/m);
		// The full tank that every vehicle begins with is no news.
		expect(notes({ stops_before_first: 1 })).toBe(notes({}));
		expect(notes({ stops_before_first: 3 })).toMatch(/^Die ersten 3 Tankstopps/m);
	});

	it('speaks of the line only where there is one', () => {
		const two = answer({
			stretches: five.slice(0, 2).map((each) => ({ ...each, line_l_per_100km: null }))
		});
		expect(consumptionView(two).notes).toContain('Für eine Linie braucht es drei Abschnitte.');
		expect(consumptionDrawing(two, 4)).toMatchObject({ line: [], key: { line: undefined } });
		expect(consumptionView(answer()).notes.join()).toContain('Verlass dich auf die Linie');
	});

	it('has every stretch in the table, newest first, with the value of the line', () => {
		const { table } = consumptionView(
			answer({ stretches: [stretch('2025-12-30', '6.10'), ...five] })
		);
		expect(table?.hint).toBe('6 Abschnitte');
		expect(table?.rows[0].cells).toEqual(['28. Juni', '600', '36,5', '6,1', '5,7']);
		// Without a line there, and with the year that is not the one of today.
		expect(table?.rows[5].cells).toEqual(['30. Dez. 2025', '600', '36,5', '6,1', '–']);
	});

	it('writes the year of a day only where the page does not say it', () => {
		const year = { ...answer().period, name: null, year: 2025 };
		const { table } = consumptionView(
			answer({ period: year, stretches: [stretch('2025-12-30', '6.10')] })
		);
		expect(table?.rows[0].cells[0]).toBe('30. Dez.');
	});
});

describe('the chart', () => {
	it('has a point for each stretch, and breaks the line at a month without one', () => {
		const { points, line, marks, readings, level } = consumptionDrawing(answer(), 4);
		expect(points.map(({ value }) => value)).toEqual([6.4, 6.62, 5.71, 5.43, 6.05]);
		// Nothing in March and April.
		expect(line.map((piece) => piece.map(({ value }) => value))).toEqual([
			[6.31, 6.42],
			[6.2, 5.9, 5.74]
		]);
		expect(marks).toEqual(points);
		expect(readings[3]).toEqual({
			day: '10. Juni',
			value: '5,4 L/100\u00a0km, 712 km',
			spoken: '10. Juni: 5,4 Liter pro 100 Kilometer auf 712 Kilometern, Mittel aus drei 5,9'
		});
		expect(level).toBe(6.24);
	});

	it('shows the value of the span before only where the two may be compared', () => {
		for (const verdict of ['too_little', null] as const)
			expect(consumptionDrawing(answer({ verdict }), 4)).toMatchObject({
				level: null,
				key: { level: undefined }
			});
	});

	it('begins with the first stop, and has room for a stop dated after today', () => {
		const young = answer({
			period: { ...answer().period, stops: { from: '2026-11-28', to: '2026-12-30' } },
			stretches: [stretch('2026-12-13', '6.0'), stretch('2026-12-30', '6.2')]
		});
		const [first, last] = consumptionDrawing(young, 4).points;
		expect(first.place).toBeCloseTo(15 / 32);
		expect(last.place).toBe(1);
	});

	it('of several years has a column and a mean for each, and nothing where nothing was measured', () => {
		const { points, line, marks, readings, ticks } = consumptionDrawing(years, 4);
		expect(points).toHaveLength(7);
		expect(line.map((piece) => piece.map(({ value }) => value))).toEqual([
			[6.51, 6.51],
			[6.02, 6.02]
		]);
		expect(line[0].map(({ place }) => place)).toEqual([0, 1 / 3]);
		// The running year ends today.
		expect(line[1][1].place).toBeLessThan(1);
		expect(marks.map(({ place }) => place)).toEqual([0.5 / 3, 2.5 / 3]);
		expect(readings.map(({ day, value }) => [day, value])).toEqual([
			['2024', '6,5 L/100\u00a0km'],
			['2026 bisher', '6,0 L/100\u00a0km']
		]);
		expect(ticks.map(({ label }) => label)).toEqual(['2024', '2025', '2026']);
		expect(consumptionView(years).table?.rows.map(({ cells }) => cells)).toEqual([
			['2026 bisher', '5', '9.000', '6,0'],
			['2025', '0', '0', '–'],
			['2024', '2', '9.000', '6,5']
		]);
	});

	it('of two years still shows every stretch: two means are no course', () => {
		const two = {
			...years,
			buckets: [bucket('2024', 0, null), bucket('2025', 3, '6.4'), bucket('2026', 5, '6.0')]
		};
		expect(consumptionDrawing(two, 4).readings).toHaveLength(two.stretches.length);
	});
});
