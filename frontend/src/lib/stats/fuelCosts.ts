import type { FuelCostStat } from '#lib/api/client.ts';
import { decimalsOf, formatFixed } from '#lib/number.ts';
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
import {
	compareRate,
	compareSum,
	said,
	type Compared,
	type StatTable,
	type StatView
} from './view.ts';

/** The page "Fuel costs": its texts and its bars, from the server's answer. */

const PER_100_KM = '/100\u00a0km';

const stops = (count: number) =>
	count === 1 ? m.stat_stop_one() : m.stat_stops({ count: String(count) });
const litres = (value: string) => `${formatFixed(value, 1)}\u00a0L`;
/** What is shown of a comparison under a fact: both numbers, and the words where the server allows them. */
const line = ({ label, value, words }: Compared) =>
	`${label}: ${value}${words ? ` · ${words}` : ''}`;

export function fuelCostsView(answer: FuelCostStat): StatView {
	const { currency, period, totals, compared, per_month: perMonth } = answer;
	const money = (value: string) => `${formatFixed(value)}\u00a0${currency}`;
	const per100 = totals?.cost_per_100km;
	const perLitre = totals?.paid_price_per_l;
	const sameSpan =
		per100 != null
			? compareRate(period, answer.cost_per_100km_verdict, {
					now: per100,
					before: compared?.cost_per_100km,
					digits: 2,
					unit: `${currency}${PER_100_KM}`
				})
			: null;
	return {
		number: totals
			? {
					label: m.stat_paid(),
					value: formatFixed(totals.paid_total),
					unit: currency,
					base: m.stat_from_stops({
						stops: stops(totals.stop_count),
						litres: litres(totals.volume_l)
					})
				}
			: null,
		missing: m.stat_no_stop(),
		compared: totals
			? compareSum(period, {
					now: totals.paid_total,
					before: compared?.paid_total,
					digits: decimalsOf(totals.paid_total),
					unit: currency
				})
			: null,
		facts: [
			...(totals && per100 != null
				? [
						{
							label: m.stat_fuel_per_100(),
							value: `${formatFixed(per100, 2)}\u00a0${currency}${PER_100_KM}`,
							more: [
								m.stat_base({
									stretches:
										totals.segment_count === 1
											? m.stat_from_stretch_one()
											: m.stat_from_stretches({ count: String(totals.segment_count) }),
									km: `${formatFixed(totals.distance_km, 0)} km`
								}),
								sameSpan && line(sameSpan)
							]
								.filter(Boolean)
								.join('\n')
						}
					]
				: []),
			...(perMonth != null
				? [
						{
							label: m.stat_per_month(),
							value: money(perMonth),
							more: m.stat_from_months({ count: String(answer.month_count) })
						}
					]
				: []),
			...(totals && perLitre != null
				? [
						{
							label: m.stat_price_per_litre(),
							value: `${formatFixed(perLitre, 3)}\u00a0${currency}/L`,
							more:
								totals.unpaid_stop_count > 0
									? m.stat_without_unpaid({ count: String(totals.unpaid_stop_count) })
									: undefined
						}
					]
				: [])
		],
		notes: notes(answer),
		table: tableOf(answer)
	};
}

function notes(answer: FuelCostStat): string[] {
	const { period, totals, per_month: perMonth, buckets } = answer;
	const bars = period.grain === 'months';
	return said([
		m.stat_note_currency({ currency: answer.currency }),
		bars && m.stat_note_lumpy(),
		cutNote(period, buckets),
		perMonth != null && m.stat_note_per_month(),
		bars && monthsSpan(buckets),
		startsLate(buckets) &&
			period.stops &&
			m.stat_note_not_logged({ date: dayText(period.stops.from) }),
		totals?.cost_per_100km != null && m.stat_note_per_100(),
		(totals?.unpaid_stop_count ?? 0) > 0 &&
			m.stat_note_unpaid({ count: String(totals?.unpaid_stop_count) })
	]);
}

function tableOf(answer: FuelCostStat): StatTable | null {
	const { period, currency } = answer;
	if (period.grain === 'entries') {
		if (answer.entries.length === 0) return null;
		return {
			caption: costsChartLabel(answer),
			hint: stops(answer.entries.length),
			columns: [m.stat_column_day(), m.stop_litres(), currency],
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
		caption: costsChartLabel(answer),
		hint: rowsCount(period, rows.length),
		columns: [
			period.grain === 'years' ? m.stats_year() : m.stat_column_month(),
			m.stats_stops(),
			m.stop_litres(),
			currency
		],
		rows: rows.toReversed().map((bucket) => ({
			key: bucket.key,
			cells: [
				bucketName(bucket),
				String(bucket.stop_count),
				formatFixed(bucket.volume_l, 1),
				formatFixed(bucket.paid_total)
			]
		}))
	};
}

/** What the bars are called, beside them. */
export const costsChartLabel = ({ period }: FuelCostStat): string =>
	period.grain === 'entries'
		? m.stat_chart_paid_stop()
		: period.grain === 'years'
			? m.stat_chart_paid_year()
			: m.stat_chart_paid_month();

/** The bars: one for each stop in a short period, else one for each month or year. */
export function costsBars(answer: FuelCostStat, wide: boolean): Bar[] {
	const { period, currency } = answer;
	if (period.grain === 'entries')
		return answer.entries.map((stop) => {
			const value = `${formatFixed(stop.paid_total)} ${currency}`;
			return {
				name: dayOfMonth(stop.local_date),
				parts: [Number(stop.paid_total)],
				reading: {
					day: stopDay(stop.local_date, period),
					value,
					spoken: `${stopDay(stop.local_date, period)}: ${value}, ${litres(stop.volume_l)}`
				}
			};
		});
	return bucketBars(loggedBuckets(answer.buckets), wide, (bucket) => {
		const value = `${formatFixed(bucket.paid_total)} ${currency}`;
		return {
			amount: Number(bucket.paid_total),
			value,
			spoken: `${value}, ${stops(bucket.stop_count)}`
		};
	});
}
