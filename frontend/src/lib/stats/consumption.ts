import type { ConsumptionStat, StatPeriod, StatStretch } from '#lib/api/client.ts';
import { formatConsumption } from '#lib/history/stops.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Drawing, Spot } from '#lib/ui/LineChart.svelte';
import { frameOf, monthTicks, named, placeOf, thinned } from './axis.ts';
import { comparedText, dayText } from './period.ts';
import { compareRate, type StatTable, type StatView } from './view.ts';

/** The page "Consumption": its texts and its chart, from the server's answer. */

/** No line break inside the unit. */
const PER_100_KM = 'L/100\u00a0km';

const km = (value: string) => `${formatFixed(value, 0)} km`;
const stretches = (count: number) =>
	count === 1 ? m.stat_stretch_one() : m.stat_stretches({ count: String(count) });
/** Without the year where it is clear: that of the page, else that of today. */
const day = (date: string, { year, today }: StatPeriod) =>
	dayText(date, date.slice(0, 4) !== String(year ?? today.slice(0, 4)));

/** The years from the first with a measured stretch on: often a vehicle begins with a single stop in December. */
const yearsOf = ({ buckets }: ConsumptionStat) =>
	buckets.slice(
		Math.max(
			0,
			buckets.findIndex(({ segment_count: count }) => count > 0)
		)
	);

/** Whether the page shows whole years; else it shows every stretch. Two years are two dashes, and no course. */
const byYear = (answer: ConsumptionStat) =>
	answer.period.grain === 'years' && yearsOf(answer).length >= 3;

export function consumptionView(answer: ConsumptionStat): StatView {
	const { period, totals, compared, lowest, highest, summer, winter } = answer;
	const value = totals?.l_per_100km;
	const mark = (stretch: StatStretch) => ({
		value: `${formatConsumption(stretch.l_per_100km)} ${PER_100_KM}`,
		more: `${km(stretch.distance_km)}, ${day(stretch.local_date, period)}`
	});
	return {
		number:
			totals && value != null
				? {
						label: m.stat_mean(),
						value: formatConsumption(value),
						unit: PER_100_KM,
						base: m.stat_base({
							stretches:
								totals.segment_count === 1
									? m.stat_from_stretch_one()
									: m.stat_from_stretches({ count: String(totals.segment_count) }),
							km: km(totals.distance_km)
						})
					}
				: null,
		missing: !totals?.stop_count
			? m.stat_no_stop()
			: answer.stops_before_first > 0
				? m.stat_needs_two_full()
				: m.stat_no_stretch(),
		compared: compareRate(period, answer.verdict, {
			now: value,
			before: compared?.l_per_100km,
			// The unit stands with the number above.
			digits: 1
		}),
		facts: [
			// One half alone would only repeat the number above.
			...(summer.l_per_100km != null && winter.l_per_100km != null
				? [
						{
							label: m.stat_summer(),
							value: `${formatConsumption(summer.l_per_100km)} ${PER_100_KM}`
						},
						{
							label: m.stat_winter(),
							value: `${formatConsumption(winter.l_per_100km)} ${PER_100_KM}`
						}
					]
				: []),
			...(lowest && highest
				? [
						{ label: m.stat_lowest_stretch(), ...mark(lowest) },
						{ label: m.stat_highest_stretch(), ...mark(highest) }
					]
				: [])
		],
		notes: notes(answer),
		table: tableOf(answer)
	};
}

function notes(answer: ConsumptionStat): string[] {
	const { not_measured: left, stops_before_first: early, stops_open: open } = answer;
	const of = (reason: (typeof left)[number]['reason']) =>
		left.filter((stretch) => stretch.reason === reason).length;
	const [missed, still] = [of('missed_stop'), of('no_distance')];
	const some = answer.stretches.length > 0;
	return [
		some && m.stat_note_stretch(),
		some && (byYear(answer) ? m.stat_note_years() : hasLine(answer) && m.stat_note_line()),
		some && !byYear(answer) && !hasLine(answer) && m.stat_note_no_line(),
		missed === 1 && m.stat_note_missed_one(),
		missed > 1 && m.stat_note_missed({ count: String(missed) }),
		still === 1 && m.stat_note_no_distance_one(),
		still > 1 && m.stat_note_no_distance({ count: String(still) }),
		// One is the full tank that every vehicle begins with.
		some && early > 1 && m.stat_note_before_first({ count: String(early) }),
		some && open === 1 && m.stat_note_open_one(),
		some && open > 1 && m.stat_note_open({ count: String(open) })
	].filter((note) => note !== false);
}

const hasLine = ({ stretches: all }: ConsumptionStat) =>
	all.some(({ line_l_per_100km: line }) => line != null);

/** The numbers of the chart, newest first. */
function tableOf(answer: ConsumptionStat): StatTable | null {
	if (answer.stretches.length === 0) return null;
	const { period } = answer;
	const dash = (value: string | null | undefined) =>
		value == null ? '–' : formatConsumption(value);
	if (byYear(answer))
		return {
			caption: m.stat_table_years(),
			hint: m.stat_table_years(),
			columns: [m.stats_year(), m.stat_column_stretches(), 'km', PER_100_KM],
			rows: yearsOf(answer)
				.toReversed()
				.map((bucket) => ({
					key: bucket.key,
					cells: [
						yearName(bucket),
						String(bucket.segment_count),
						formatFixed(bucket.distance_km, 0),
						dash(bucket.l_per_100km)
					]
				}))
		};
	return {
		caption: m.stat_table_stretches(),
		hint: stretches(answer.stretches.length),
		columns: [m.stat_column_until(), 'km', m.stop_litres(), PER_100_KM, m.stat_column_line()],
		rows: answer.stretches.toReversed().map((stretch) => ({
			key: stretch.stop_id,
			cells: [
				day(stretch.local_date, period),
				formatFixed(stretch.distance_km, 0),
				formatFixed(stretch.volume_l, 1),
				formatConsumption(stretch.l_per_100km),
				dash(stretch.line_l_per_100km)
			]
		}))
	};
}

const yearName = ({ key, state }: ConsumptionStat['buckets'][number]) =>
	state === 'running' ? m.costs_year_so_far({ year: key }) : key;

/** Beside the title of the chart. */
export const chartNote = ({ stretches: all }: ConsumptionStat): string => stretches(all.length);

/** The chart, with room for `most` names below it. Only for an answer with a stretch. */
export const consumptionDrawing = (answer: ConsumptionStat, most: number): Drawing =>
	byYear(answer) ? yearDrawing(answer, most) : stretchDrawing(answer, most);

/** Whole calendar months between two dates. */
const monthsBetween = (from: string, to: string) => {
	const count = (date: string) => Number(date.slice(0, 4)) * 12 + Number(date.slice(5, 7));
	return count(to) - count(from) - 1;
};

/** Every stretch where it ends, and the line through the mean of three, which stops at a month without a measured stretch. */
function stretchDrawing(answer: ConsumptionStat, most: number): Drawing {
	const { period, stretches: all, compared, verdict } = answer;
	const { from, to } = frameOf(period, all[all.length - 1].local_date);
	const spot = (date: string, value: string): Spot => ({
		place: placeOf(date, from, to),
		value: Number(value)
	});
	const line: Spot[][] = [];
	let before: string | null = null;
	for (const { local_date: date, line_l_per_100km: value } of all) {
		if (value == null) continue;
		if (before === null || monthsBetween(before, date) > 0) line.push([]);
		line[line.length - 1].push(spot(date, value));
		before = date;
	}
	const points = all.map((stretch) => spot(stretch.local_date, stretch.l_per_100km));
	// Only where the two may be compared at all.
	const level =
		compared?.l_per_100km != null && verdict && verdict !== 'too_little'
			? Number(compared.l_per_100km)
			: null;
	const values = points.map(({ value }) => value);
	const [low, high] = [Math.min(...values), Math.max(...values)].map(String);
	const latest = all[all.length - 1];
	return {
		heights: named([
			...values,
			...line.flat().map(({ value }) => value),
			...(level === null ? [] : [level])
		]),
		ticks: monthTicks(from, to, most),
		points,
		line,
		level,
		marks: points,
		readings: all.map((stretch) => {
			const value = formatConsumption(stretch.l_per_100km);
			return {
				day: day(stretch.local_date, period),
				value: `${value} ${PER_100_KM}, ${km(stretch.distance_km)}`,
				spoken: [
					m.stat_stretch_spoken({
						date: day(stretch.local_date, period),
						value,
						km: formatFixed(stretch.distance_km, 0)
					}),
					stretch.line_l_per_100km != null &&
						m.stat_line_spoken({ value: formatConsumption(stretch.line_l_per_100km) })
				]
					.filter(Boolean)
					.join(', ')
			};
		}),
		key: {
			point: m.stat_key_stretch(),
			line: line.length > 0 ? m.stat_key_line() : undefined,
			level: level === null ? undefined : comparedText(period)
		},
		spoken:
			all.length === 1
				? m.stat_consumption_spoken_one({ value: formatConsumption(latest.l_per_100km) })
				: m.stat_consumption_spoken({
						count: String(all.length),
						low: formatConsumption(low),
						high: formatConsumption(high),
						last: formatConsumption(latest.l_per_100km)
					})
	};
}

/**
 * Several years: a column for each. The points stay, small; the line is the mean of a year, from its first to its last day, and only it
 * can be read. *Why: hundreds of points cannot be told apart by a finger, and the question here is whether the years differ.*
 */
function yearDrawing(answer: ConsumptionStat, most: number): Drawing {
	const { stretches: all } = answer;
	const buckets = yearsOf(answer);
	const column = (date: string) => {
		const index = buckets.findIndex(({ key }) => key === date.slice(0, 4));
		const year = date.slice(0, 4);
		return (index + placeOf(date, `${year}-01-01`, `${year}-12-31`)) / buckets.length;
	};
	const measured = buckets.flatMap((bucket, index) =>
		bucket.l_per_100km == null
			? []
			: [{ bucket, middle: (index + 0.5) / buckets.length, value: Number(bucket.l_per_100km) }]
	);
	const points = all.map(({ local_date: date, l_per_100km: value }) => ({
		place: column(date),
		value: Number(value)
	}));
	const mean = (bucket: ConsumptionStat['buckets'][number]) =>
		formatConsumption(bucket.l_per_100km ?? '0');
	return {
		heights: named(points.map(({ value }) => value)),
		ticks: thinned(
			buckets.map(({ key }, index) => ({ place: (index + 0.5) / buckets.length, label: key })),
			most
		),
		points,
		line: measured.map(({ bucket, value }) => [
			{ place: column(bucket.from), value },
			{ place: column(bucket.to), value }
		]),
		level: null,
		marks: measured.map(({ middle, value }) => ({ place: middle, value })),
		readings: measured.map(({ bucket }) => ({
			day: yearName(bucket),
			value: `${mean(bucket)} ${PER_100_KM}`,
			spoken: m.stat_year_spoken({
				year: yearName(bucket),
				value: mean(bucket),
				stretches: stretches(bucket.segment_count)
			})
		})),
		key: { point: m.stat_key_stretch(), line: m.stat_key_year() },
		spoken: m.stat_years_spoken({
			years: measured.map(({ bucket }) => `${bucket.key}: ${mean(bucket)}`).join(', ')
		})
	};
}
