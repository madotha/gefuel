import type { StatMedian, StopStat } from '#lib/api/client.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Bar } from '#lib/ui/MonthBars.svelte';
import {
	bucketBars,
	bucketName,
	cutNote,
	dayOfMonth,
	isReadable,
	loggedBuckets,
	monthsSpan,
	rowsCount,
	startsLate,
	stopDay
} from './bars.ts';
import { dayText } from './period.ts';
import { compareSum, said, type Fact, type StatTable, type StatView } from './view.ts';

/** The page "Fuel stops": its texts and its bars, from the server's answer. */

const stops = (count: number) =>
	count === 1 ? m.stat_stop_one() : m.stat_stops({ count: String(count) });
const litres = (value: string) => `${formatFixed(value, 1)}\u00a0L`;

/** A median is exact, so it can end in a half: a whole number of days is shown whole. */
const days = (value: string) => {
	const text = formatFixed(value, Number(value) % 1 === 0 ? 0 : 1);
	return Number(value) === 1 ? m.stat_day_one() : m.stat_days({ count: text });
};

/** One of the three middle values; without one the fact says why. */
function middle(
	label: string,
	{ value, count }: StatMedian,
	show: (value: string) => string,
	why: string
): Fact {
	return value == null
		? { label, value: '–', more: why }
		: {
				label,
				value: show(value),
				more: count === 1 ? m.stat_middle_of_one() : m.stat_middle_of({ count: String(count) })
			};
}

/** The server gives a middle value from this many stops in the period on. */
const FROM_STOPS = 3;

/** Why there are no days or no kilometres between the stops. */
function whyNone({ totals, days_between: days }: StopStat, what: 'days' | 'km'): string {
	if ((totals?.stop_count ?? 0) < FROM_STOPS) return m.stat_needs_stops();
	// Without a single way between two stops there is a missing one before each of them.
	return what === 'days' || days.count === 0 ? m.stat_no_way_missing() : m.stat_no_way_km();
}

export function stopsView(answer: StopStat): StatView {
	const { period, totals, compared } = answer;
	const some = [answer.days_between, answer.litres_per_stop, answer.km_per_tank].some(
		({ value }) => value != null
	);
	return {
		number: totals
			? {
					label: m.stat_count(),
					value: String(totals.stop_count),
					unit: totals.stop_count === 1 ? m.stat_unit_stop_one() : m.stat_unit_stops(),
					base: m.stat_litres_filled({ litres: litres(totals.volume_l) })
				}
			: null,
		missing: m.stat_no_stop(),
		compared: totals
			? compareSum(period, {
					now: String(totals.stop_count),
					before: compared && String(compared.stop_count),
					digits: 0
				})
			: null,
		facts: totals
			? [
					middle(m.stat_days_between(), answer.days_between, days, whyNone(answer, 'days')),
					middle(
						m.stat_litres_per_stop(),
						answer.litres_per_stop,
						(value) => litres(value),
						m.stat_needs_stops()
					),
					middle(
						m.stat_km_per_tank(),
						answer.km_per_tank,
						(value) => `${formatFixed(value, 0)}\u00a0km`,
						whyNone(answer, 'km')
					)
				]
			: [],
		notes: said([
			some && m.stat_note_middle(),
			answer.km_per_tank.value != null && m.stat_note_per_tank(),
			answer.stops_after_missing === 1 && m.stat_note_after_missing_one(),
			answer.stops_after_missing > 1 &&
				m.stat_note_after_missing({ count: String(answer.stops_after_missing) }),
			cutNote(period, answer.buckets),
			period.grain === 'months' && monthsSpan(answer.buckets),
			startsLate(answer.buckets) &&
				period.stops &&
				m.stat_note_not_logged({ date: dayText(period.stops.from) })
		]),
		table: tableOf(answer)
	};
}

function tableOf(answer: StopStat): StatTable | null {
	const { period } = answer;
	if (period.grain === 'entries') {
		if (answer.entries.length === 0) return null;
		return {
			caption: stopsChartLabel(answer),
			hint: stops(answer.entries.length),
			columns: [m.stat_column_day(), m.stop_litres(), answer.currency],
			rows: answer.entries.toReversed().map((stop) => ({
				key: stop.stop_id,
				cells: [
					stopDay(stop.local_date, period),
					formatFixed(stop.volume_l, 1),
					formatFixed(stop.paid_total)
				]
			}))
		};
	}
	const rows = loggedBuckets(answer.buckets).filter(isReadable);
	if (rows.length === 0) return null;
	return {
		caption: stopsChartLabel(answer),
		hint: rowsCount(period, rows.length),
		columns: [
			period.grain === 'years' ? m.stats_year() : m.stat_column_month(),
			m.stats_stops(),
			m.stop_litres()
		],
		rows: rows.toReversed().map((bucket) => ({
			key: bucket.key,
			cells: [bucketName(bucket), String(bucket.stop_count), formatFixed(bucket.volume_l, 1)]
		}))
	};
}

/** What the bars are called, beside them. */
export const stopsChartLabel = ({ period }: StopStat): string =>
	period.grain === 'entries'
		? m.stat_chart_litres_stop()
		: period.grain === 'years'
			? m.stat_chart_stops_year()
			: m.stat_chart_stops_month();

/** The bars: the litres of each stop in a short period, else the stops of each month or year. */
export function stopsBars(answer: StopStat, wide: boolean): Bar[] {
	const { period } = answer;
	if (period.grain === 'entries')
		return answer.entries.map((stop) => {
			const value = litres(stop.volume_l);
			return {
				name: dayOfMonth(stop.local_date),
				parts: [Number(stop.volume_l)],
				reading: {
					day: stopDay(stop.local_date, period),
					value,
					spoken: `${stopDay(stop.local_date, period)}: ${value}`
				}
			};
		});
	return bucketBars(loggedBuckets(answer.buckets), wide, (bucket) => ({
		amount: bucket.stop_count,
		value: stops(bucket.stop_count),
		spoken: stops(bucket.stop_count)
	}));
}
