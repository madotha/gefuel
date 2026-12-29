import type { SavingsStat } from '#lib/api/client.ts';
import { add, compare, dec, formatDecimal, sub } from '#lib/calc/index.ts';
import { decimalsOf, formatFixed } from '#lib/number.ts';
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
	monthsSpan,
	rowsCount,
	startsLate,
	stopDay
} from './bars.ts';
import { dayText } from './period.ts';
import { compareSum, said, type Fact, type StatTable, type StatView } from './view.ts';

/** The page "Saved": its texts and its bars, from the server's answer. Less or more is never judged. */

const stops = (count: number) =>
	count === 1 ? m.stat_stop_one() : m.stat_stops({ count: String(count) });

const isZero = (value: string) => compare(dec(value), dec('0')) === 0;

export function savingsView(answer: SavingsStat): StatView {
	const { currency, period, totals, compared, buckets } = answer;
	return {
		number: totals
			? {
					label: m.stat_title_savings(),
					value: formatFixed(totals.saved_total),
					unit: currency,
					base:
						totals.saved_percent == null
							? m.stat_from_stops_only({ stops: stops(totals.stop_count) })
							: m.stat_saved_share({
									percent: formatFixed(totals.saved_percent, 1),
									amount: `${formatFixed(totals.pump_total)}\u00a0${currency}`
								})
				}
			: null,
		missing: m.stat_no_stop(),
		compared: compareSum(period, {
			now: totals?.saved_total,
			before: compared?.saved_total,
			digits: decimalsOf(totals?.saved_total ?? ''),
			unit: currency
		}),
		facts: facts(answer),
		notes: said([
			m.stat_note_currency({ currency }),
			totals && !isZero(restOnly(totals)) && m.stat_note_rest(),
			cutNote(period, buckets),
			period.grain === 'months' && monthsSpan(buckets),
			startsLate(buckets) &&
				period.stops &&
				m.stat_note_not_logged({ date: dayText(period.stops.from) })
		]),
		table: tableOf(answer),
		...(answer.possible
			? {}
			: {
					notOffered: { title: m.stat_savings_none_title(), text: m.stat_savings_none_text() }
				})
	};
}

type Totals = NonNullable<SavingsStat['totals']>;

/** The rest without the vouchers for a whole stop: nobody would call 84.00 "rounding". */
const restOnly = ({ rest_total: rest, voucher_total: voucher }: Totals): string =>
	formatDecimal(sub(dec(rest), dec(voucher)));

/** Discount, vouchers and the rest: together they are the number of the page. */
function facts({ currency, totals }: SavingsStat): Fact[] {
	if (!totals) return [];
	const digits = decimalsOf(totals.saved_total);
	const money = (value: string) => `${formatFixed(value, digits)}\u00a0${currency}`;
	const vouchers = !isZero(totals.voucher_total);
	return [
		{
			label: m.stat_by_discount(),
			value: money(totals.discount_total),
			more:
				totals.discount_stop_count > 0
					? m.stat_from_stops_only({ stops: stops(totals.discount_stop_count) })
					: undefined
		},
		...(vouchers
			? [
					{
						label: m.stat_by_voucher(),
						value: money(totals.voucher_total),
						more: m.stat_by_voucher_more()
					}
				]
			: []),
		{ label: m.stat_by_rest(), value: money(restOnly(totals)) },
		{ label: m.stat_paid(), value: money(totals.paid_total) }
	];
}

/** Columns: the savings first, then what they are made of. "Other" holds the vouchers, too. */
function tableOf(answer: SavingsStat): StatTable | null {
	const { period, entries } = answer;
	const caption = savingsChartLabel(answer);
	const columns = [m.stat_column_saved(), m.stat_column_discount(), m.stat_column_rest()];
	if (period.grain === 'entries') {
		if (entries.length === 0) return null;
		return {
			caption,
			hint: stops(entries.length),
			columns: [m.stat_column_day(), ...columns],
			rows: entries.toReversed().map((stop) => ({
				key: stop.stop_id,
				cells: [
					stopDay(stop.local_date, period),
					...[savedAt(stop), stop.discount, stop.rest].map((value) => formatFixed(value))
				]
			}))
		};
	}
	const rows = loggedBuckets(answer.buckets).filter(isReadable);
	if (rows.length === 0) return null;
	return {
		caption,
		hint: rowsCount(period, rows.length),
		columns: [bucketColumn(period), ...columns],
		rows: rows.toReversed().map((bucket) => ({
			key: bucket.key,
			cells: [
				bucketName(bucket),
				...[bucket.saved_total, bucket.discount_total, bucket.rest_total].map((value) =>
					formatFixed(value)
				)
			]
		}))
	};
}

/** What a stop saved; the server sends its two parts. */
const savedAt = ({ discount, rest }: SavingsStat['entries'][number]): string =>
	formatDecimal(add(dec(discount), dec(rest)));

/** What the bars are called, beside them. */
export const savingsChartLabel = ({ period }: SavingsStat): string =>
	period.grain === 'entries'
		? m.stat_chart_saved_stop()
		: period.grain === 'years'
			? m.stat_chart_saved_year()
			: m.stat_chart_saved_month();

/** The bars: one for each stop in a short period, else one for each month or year. Below zero where more was paid than at the pump. */
export function savingsBars(answer: SavingsStat, wide: boolean): Bar[] {
	const { period, currency } = answer;
	const read = (saved: string, discount: string, rest: string) => {
		const value = `${formatFixed(saved)} ${currency}`;
		return {
			amount: Number(saved),
			value,
			spoken: m.stat_saved_spoken({
				value,
				discount: formatFixed(discount),
				rest: formatFixed(rest)
			})
		};
	};
	if (period.grain === 'entries')
		return answer.entries.map((stop) => {
			const { amount, value, spoken } = read(savedAt(stop), stop.discount, stop.rest);
			const day = stopDay(stop.local_date, period);
			return {
				name: dayOfMonth(stop.local_date),
				parts: [amount],
				reading: { day, value, spoken: `${day}: ${spoken}` }
			};
		});
	return bucketBars(loggedBuckets(answer.buckets), wide, (bucket) =>
		read(bucket.saved_total, bucket.discount_total, bucket.rest_total)
	);
}
