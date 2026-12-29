import type { PriceStat, StatPriceMark } from '#lib/api/client.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { fuelName } from '#lib/vehicles/vehicles.ts';
import type { Drawing, Spot } from '#lib/ui/LineChart.svelte';
import { frameOf, monthTicks, named, placeOf } from './axis.ts';
import { stopDay } from './bars.ts';
import { said, type Fact, type StatTable, type StatView } from './view.ts';

/** The page "Price per litre": its texts and its chart, from the server's answer. */

const stops = (count: number) =>
	count === 1 ? m.stat_stop_one() : m.stat_stops({ count: String(count) });
/** Three decimals, as a stop shows them. */
const price = (value: string) => formatFixed(value, 3);
const unitOf = ({ currency }: PriceStat) => `${currency}/L`;

/** Whether the price paid is that of the pump at every stop: then there is one line, not two on top of each other. */
const alike = ({ prices }: PriceStat) =>
	prices.every(({ paid_price_per_l: paid, pump_price_per_l: pump }) => paid === pump);

export function priceView(answer: PriceStat): StatView {
	const { period, last, left_out: left } = answer;
	const unit = unitOf(answer);
	const mark = (label: string, found: StatPriceMark | null | undefined): Fact[] =>
		found
			? [
					{
						label,
						value: `${price(found.price_per_l)}\u00a0${unit}`,
						more: [stopDay(found.local_date, period), found.station_name].filter(Boolean).join(', ')
					}
				]
			: [];
	return {
		number:
			last && answer.currency
				? {
						label: m.stat_price_last(),
						value: price(last.pump_price_per_l),
						unit,
						base:
							last.paid_price_per_l == null
								? m.stat_price_base_unpaid({ date: stopDay(last.local_date, period) })
								: m.stat_price_base({
										date: stopDay(last.local_date, period),
										paid: `${price(last.paid_price_per_l)} ${unit}`
									})
					}
				: null,
		missing: left.free > 0 ? m.stat_price_all_free() : m.stat_no_stop(),
		compared: null,
		facts: [
			...mark(m.stat_pump_lowest(), answer.pump.lowest),
			...mark(m.stat_pump_highest(), answer.pump.highest),
			...mark(m.stat_paid_lowest(), answer.paid.lowest),
			...mark(m.stat_paid_highest(), answer.paid.highest)
		],
		notes: notes(answer),
		table: tableOf(answer)
	};
}

function notes(answer: PriceStat): string[] {
	const { prices, left_out: left, currency } = answer;
	const some = prices.length > 0 && currency;
	return said([
		some &&
			answer.fuel_type &&
			m.stat_price_lines({
				fuel: fuelName(answer.fuel_type, answer.fuel_type_other),
				currency
			}),
		some && prices.length > 1 && m.stat_note_price_points(),
		some && !alike(answer) && m.stat_note_paid_price(),
		some && prices.length > 1 && alike(answer) && m.stat_note_price_alike(),
		answer.unpaid_stop_count > 0 &&
			m.stat_note_unpaid_price({ stops: stops(answer.unpaid_stop_count) }),
		left.free > 0 && m.stat_note_left_free({ stops: stops(left.free) }),
		left.other_currency > 0 && m.stat_note_left_currency({ stops: stops(left.other_currency) }),
		left.other_fuel > 0 && m.stat_note_left_fuel({ stops: stops(left.other_fuel) })
	]);
}

function tableOf(answer: PriceStat): StatTable | null {
	const { prices, period } = answer;
	if (prices.length === 0) return null;
	return {
		caption: m.stat_table_prices(),
		hint: stops(prices.length),
		columns: [m.stat_column_day(), m.stat_column_pump(), m.stat_column_paid()],
		rows: prices.toReversed().map((stop) => ({
			key: stop.stop_id,
			cells: [
				stopDay(stop.local_date, period),
				price(stop.pump_price_per_l),
				stop.paid_price_per_l == null ? '–' : price(stop.paid_price_per_l)
			]
		}))
	};
}

/** Beside the title of the chart. */
export const priceNote = ({ prices }: PriceStat): string => stops(prices.length);

/** The line of the pump and, beside it, the one of the price paid: the stops joined one to the next, never a course between them. */
export function priceDrawing(answer: PriceStat, most: number): Drawing {
	const { period, prices } = answer;
	const unit = unitOf(answer);
	const { from, to } = frameOf(period, prices[prices.length - 1].local_date);
	const spot = (date: string, value: string): Spot => ({
		place: placeOf(date, from, to),
		value: Number(value)
	});
	const pump = prices.map((stop) => spot(stop.local_date, stop.pump_price_per_l));
	const paid = prices.map((stop) =>
		stop.paid_price_per_l == null ? null : spot(stop.local_date, stop.paid_price_per_l)
	);
	const same = alike(answer);
	const paidSpots = same ? [] : paid.filter((each) => each !== null);
	// A gap where nothing was paid: the line stops there.
	const paidLine: Spot[][] = [];
	if (!same)
		paid.reduce<Spot[] | null>((piece, each) => {
			if (each === null) return null;
			if (piece === null) paidLine.push((piece = []));
			piece.push(each);
			return piece;
		}, null);
	const lowest = Math.min(...pump.map(({ value }) => value));
	const highest = Math.max(...pump.map(({ value }) => value));
	const [low, high] = [lowest, highest].map(String);
	const newest = prices[prices.length - 1];
	const newestPaid =
		paidSpots.length > 0 ? prices.findLast((stop) => stop.paid_price_per_l != null) : undefined;
	return {
		heights: named([...pump, ...paidSpots].map(({ value }) => value)),
		ticks: monthTicks(from, to, most),
		points: pump,
		line: pump.length > 1 ? [pump] : [],
		level: null,
		marks: pump,
		second: same
			? undefined
			: {
					points: paidSpots,
					line: paidLine.filter((piece) => piece.length > 1),
					marks: paid
				},
		readings: prices.map((stop) => {
			const day = stopDay(stop.local_date, period);
			const here = price(stop.pump_price_per_l);
			const bought = stop.paid_price_per_l == null ? null : price(stop.paid_price_per_l);
			return {
				day,
				value: same
					? here
					: bought === null
						? m.stat_price_reading_unpaid({ pump: here })
						: m.stat_price_reading({ pump: here, paid: bought }),
				spoken: same
					? m.stat_price_spoken_alike({ date: day, pump: here, unit })
					: bought === null
						? m.stat_price_spoken_unpaid({ date: day, pump: here, unit })
						: m.stat_price_spoken_both({ date: day, pump: here, paid: bought, unit })
			};
		}),
		key: {
			point: m.stat_key_stop(),
			line: pump.length > 1 ? (same ? m.stat_key_price_alike() : m.stat_key_pump()) : undefined,
			second: same ? undefined : m.stat_key_paid()
		},
		spoken:
			prices.length === 1
				? m.stat_price_spoken_one({
						pump: price(newest.pump_price_per_l),
						unit
					})
				: [
						m.stat_price_spoken({
							count: String(prices.length),
							unit,
							low: price(String(low)),
							high: price(String(high)),
							last: price(newest.pump_price_per_l)
						}),
						newestPaid &&
							m.stat_price_spoken_paid({ last: price(newestPaid.paid_price_per_l as string) })
					]
						.filter(Boolean)
						.join(' ')
	};
}
