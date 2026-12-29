import type { DistanceStat } from '#lib/api/client.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Bar } from '#lib/ui/MonthBars.svelte';
import {
	bucketBars,
	bucketColumn,
	bucketName,
	cutNote,
	dayOfMonth,
	isReadable,
	loggedBuckets,
	rowsCount,
	stopDay
} from './bars.ts';
import { dayText } from './period.ts';
import { compareSum, said, type Fact, type StatTable, type StatView } from './view.ts';

/** The page "Kilometres": its texts and its bars, from the server's answer. */

const km = (value: string) => `${formatFixed(value, 0)}\u00a0km`;

/** An estimate is no more exact than it can be: tens below 1,000 km, hundreds below 100,000, else thousands. Null: nothing is left of it. */
export function roughKm(value: string): string | null {
	const exact = Number(value);
	const step = exact < 1_000 ? 10 : exact < 100_000 ? 100 : 1_000;
	const rough = Math.round(exact / step) * step;
	return rough === 0 ? null : km(String(rough));
}

/** The table adds up to the number: when a way has a decimal, all of them show one. */
const digitsOf = ({ entries, buckets }: DistanceStat): number =>
	[...entries, ...buckets].some(({ driven_km: driven }) => Number(driven ?? 0) % 1 !== 0) ? 1 : 0;

/** The estimate is about today: beside a year that is over it would be read as that year's. */
const isPast = ({ year, today }: DistanceStat['period']): boolean =>
	year != null && year < Number(today.slice(0, 4));

export function distanceView(answer: DistanceStat): StatView {
	const { period, totals } = answer;
	return {
		number: totals
			? {
					label: m.stat_driven(),
					value: formatFixed(totals.driven_km, 0),
					unit: 'km',
					base: totals.from
						? m.stat_driven_between({ from: dayText(totals.from), to: dayText(totals.to) })
						: m.stat_driven_since_purchase({ to: dayText(totals.to) })
				}
			: null,
		missing: m.stat_no_way(),
		compared: compareSum(period, {
			now: totals?.driven_km,
			before: answer.compared_km,
			digits: 0,
			unit: 'km'
		}),
		facts: facts(answer),
		notes: notes(answer),
		table: tableOf(answer)
	};
}

function facts({ period, totals, year_estimate: year, archive_km: archive }: DistanceStat): Fact[] {
	const all: Fact[] = [];
	if (totals)
		all.push(
			totals.km_per_day == null
				? { label: m.stat_km_per_day(), value: '–', more: m.stat_km_per_day_needs() }
				: { label: m.stat_km_per_day(), value: `${formatFixed(totals.km_per_day, 1)}\u00a0km` }
		);
	const pace = year && !isPast(period) ? roughKm(year.driven_km) : null;
	if (year && pace !== null)
		all.push({
			label: m.stat_year_pace(),
			value: m.stat_year_pace_value({ km: pace }),
			more: m.stat_year_pace_from({
				from: dayText(year.from_readings.from),
				to: dayText(year.from_readings.to)
			})
		});
	// It is told beside the kilometres it is not in.
	if (totals && archive != null && Number(archive) > 0)
		all.push({ label: m.stat_archive_km(), value: km(archive), more: m.stat_archive_km_more() });
	return all;
}

function notes(answer: DistanceStat): string[] {
	const { period, buckets, first_reading: first, stops_without_reading: without } = answer;
	const gap = loggedBuckets(buckets).some(
		(bucket) => isReadable(bucket) && bucket.driven_km == null
	);
	return said([
		answer.totals && m.stat_note_ways(),
		answer.totals && gap && m.stat_note_gap(),
		without === 1 && m.stat_note_no_reading_one(),
		without > 1 && m.stat_note_no_reading({ count: String(without) }),
		// Bought on a day nobody entered: the log begins with the first stop.
		cutNote(period, buckets, first ?? (answer.totals ? period.stops?.from : null)),
		first &&
			period.span &&
			first > period.span.from &&
			first <= period.span.to &&
			m.stat_note_first_reading({ date: dayText(first) })
	]);
}

function tableOf(answer: DistanceStat): StatTable | null {
	const { period, entries } = answer;
	const caption = distanceChartLabel(answer);
	const digits = digitsOf(answer);
	if (period.grain === 'entries') {
		if (entries.length === 0) return null;
		return {
			caption,
			hint:
				entries.length === 1 ? m.stat_ways_one() : m.stat_ways({ count: String(entries.length) }),
			columns: [m.stat_column_until(), 'km'],
			rows: entries.toReversed().map((way) => ({
				key: way.stop_id,
				cells: [stopDay(way.local_date, period), formatFixed(way.driven_km, digits)]
			}))
		};
	}
	const rows = loggedBuckets(answer.buckets).filter(isReadable);
	// Only gaps say no more than that there is no number.
	if (rows.every(({ driven_km: driven }) => driven == null)) return null;
	return {
		caption,
		hint: rowsCount(period, rows.length),
		columns: [bucketColumn(period), 'km'],
		rows: rows.toReversed().map((bucket) => ({
			key: bucket.key,
			cells: [
				bucketName(bucket),
				bucket.driven_km == null ? '–' : formatFixed(bucket.driven_km, digits)
			]
		}))
	};
}

/** What the bars are called, beside them. */
export const distanceChartLabel = ({ period }: DistanceStat): string =>
	period.grain === 'entries'
		? m.stat_chart_km_way()
		: period.grain === 'years'
			? m.stat_chart_km_year()
			: m.stat_chart_km_quarter();

/** The bars: one for each way from reading to reading in a short period, else one for each quarter or year. */
export function distanceBars(answer: DistanceStat, wide: boolean): Bar[] {
	const { period } = answer;
	if (period.grain === 'entries')
		return answer.entries.map((way) => {
			const [day, value] = [stopDay(way.local_date, period), km(way.driven_km)];
			return {
				name: dayOfMonth(way.local_date),
				parts: [Number(way.driven_km)],
				reading: { day, value, spoken: `${day}: ${value}` }
			};
		});
	return bucketBars(loggedBuckets(answer.buckets), wide, ({ driven_km: driven }) => {
		const value = driven == null ? m.stat_km_unknown() : km(driven);
		return { amount: driven == null ? null : Number(driven), value, spoken: value };
	});
}
