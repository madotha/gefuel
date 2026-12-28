import type { FuelStop, HistoryMonth } from '#lib/api/client.ts';
import { dec, formatDecimal, isPositive, paidTotalWithCoupon, savings } from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Entry } from './entry.ts';
import { roundingOf } from '#lib/stops/prices.ts';

/** How a fuel stop is shown in the history and on its page: texts and grouping, no calculation. */

/** A decimal string of the API with exactly its decimals ("80.90" stays "80.90"). */
export function formatExact(value: string, locale: string = regionLocale()): string {
	const digits = value.split('.')[1]?.length ?? 0;
	return new Intl.NumberFormat(locale, {
		minimumFractionDigits: digits,
		maximumFractionDigits: digits
	}).format(value as `${number}`);
}

/** Litres: at least two decimals, a third one only when it is there. */
export const formatLitres = (value: string, locale: string = regionLocale()): string =>
	new Intl.NumberFormat(locale, { minimumFractionDigits: 2, maximumFractionDigits: 3 }).format(
		value as `${number}`
	);

/** L/100 km, always with one decimal. */
export const formatConsumption = (value: string, locale: string = regionLocale()): string =>
	new Intl.NumberFormat(locale, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(
		value as `${number}`
	);

const dateFormat = (
	value: string,
	options: Intl.DateTimeFormatOptions,
	locale: string = regionLocale()
) => new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' }).format(new Date(value));

/** "Sa., 12. Dez.": the day of a stop inside its month. */
export const formatDay = (date: string, locale?: string): string =>
	dateFormat(`${date}T00:00:00Z`, { weekday: 'short', day: 'numeric', month: 'short' }, locale);

/** "Sa., 12. Dez. 2026, 17:42": the clock on the wall where the stop was made. */
export const formatMoment = (instant: string, locale?: string): string =>
	dateFormat(
		`${instant.slice(0, 16)}:00Z`,
		{
			weekday: 'short',
			day: 'numeric',
			month: 'short',
			year: 'numeric',
			hour: '2-digit',
			minute: '2-digit'
		},
		locale
	);

/** "Dezember 2026" for "2026-12". */
export const formatMonth = (month: string, locale?: string): string =>
	dateFormat(`${month}-01T00:00:00Z`, { month: 'long', year: 'numeric' }, locale);

export interface MonthGroup {
	/** `YYYY-MM`. */
	month: string;
	entries: Entry[];
	/** From the server: the list is paged, so a month may not be loaded completely. */
	total: HistoryMonth | null;
	/** Its words for the head of the month. */
	head: MonthHead | null;
}

/**
 * The loaded entries by month of their local date, newest first. They come in the order of their instants, which
 * can differ from the order of the dates around midnight in another time zone: a month never appears twice.
 */
export function byMonth(entries: readonly Entry[], totals: readonly HistoryMonth[]): MonthGroup[] {
	const groups: Record<string, Entry[]> = {};
	for (const entry of entries) (groups[entry.local_date.slice(0, 7)] ??= []).push(entry);
	return Object.keys(groups)
		.sort()
		.reverse()
		.map((month) => {
			const total = totals.find((other) => other.month === month) ?? null;
			return { month, entries: groups[month], total, head: total && monthHead(total) };
		});
}

export const stopCount = (count: number): string =>
	count === 1 ? m.history_month_one() : m.history_month_count({ count: String(count) });

/** What stands in the head of a month: how many, the total, and with both kinds what each of them is. */
export interface MonthHead {
	count: string;
	total: string;
	split?: string;
}

export function monthHead(total: HistoryMonth): MonthHead {
	const { stop_count: stops, cost_count: costs } = total;
	const count = String(stops + costs);
	return {
		// Only fuel stops: as in a history without costs.
		count:
			costs === 0
				? stopCount(stops)
				: count === '1'
					? m.history_month_entry()
					: m.history_month_entries({ count }),
		total: formatExact(total.total),
		split:
			stops > 0 && costs > 0
				? m.history_month_split({
						fuel: formatExact(total.fuel_total),
						costs: formatExact(total.other_total)
					})
				: undefined
	};
}

/** Why a stop shows no consumption: a short text for the list and a sentence for its page. */
export function noConsumption(stop: FuelStop): { short: string; text: string } | null {
	if (stop.consumption.state === 'known') return null;
	if (!stop.is_full) return { short: m.detail_partial(), text: m.detail_why_partial() };
	if (stop.odometer_km === null || stop.odometer_km === undefined) {
		return { short: m.detail_no_odometer(), text: m.detail_why_no_odometer() };
	}
	if (stop.consumption.state === 'none') {
		return { short: m.detail_first_full(), text: m.detail_why_first_full() };
	}
	if (stop.missed_previous) return { short: m.detail_missed(), text: m.detail_why_missed() };
	return { short: m.detail_not_measurable(), text: m.detail_why_not_measurable() };
}

/** Nothing was asked for the fuel. A voucher for all of it is something else: that fuel had a price. */
export const isFreeFuel = (stop: Pick<FuelStop, 'pump_total'>): boolean =>
	dec(stop.pump_total).units === 0n;

/** The amount paid for a row or a card; "free" has no currency. */
export const paidOf = (
	stop: Pick<FuelStop, 'pump_total' | 'paid_total' | 'currency'>
): { amount: string; currency: string } =>
	isFreeFuel(stop)
		? { amount: m.stop_free(), currency: '' }
		: { amount: formatExact(stop.paid_total), currency: stop.currency };

/** Litres and what one cost, for the second line of a row. */
export const fuelLine = (
	stop: Pick<FuelStop, 'volume_l' | 'pump_total' | 'paid_price_per_l' | 'currency'>
): string =>
	[
		`${formatLitres(stop.volume_l)} ${m.unit_litre()}`,
		!isFreeFuel(stop) && `${formatExact(stop.paid_price_per_l)} ${stop.currency}/${m.unit_litre()}`
	]
		.filter(Boolean)
		.join(' · ');

/**
 * What lies between the price at the pump and the price paid, in the stop's currency: the discount, and the effective price
 * with the rounding when something else was paid.
 */
export function priceSteps(
	stop: Pick<FuelStop, 'pump_total' | 'volume_l' | 'coupon_per_l' | 'paid_total' | 'currency'>
): { label: string; hint: string; amount: string }[] {
	const decimals = currencyDecimals(stop.currency);
	const pumpTotal = dec(stop.pump_total);
	const paid = dec(stop.paid_total);
	const coupon = stop.coupon_per_l ? dec(stop.coupon_per_l) : null;
	const { discount } = savings(pumpTotal, dec(stop.volume_l), coupon, paid, decimals);
	const effective = formatDecimal(
		paidTotalWithCoupon(pumpTotal, dec(stop.volume_l), coupon, decimals)
	);
	const calculated = m.detail_calculated();
	const steps = isPositive(discount)
		? [
				{
					label: m.detail_discount(),
					hint: calculated,
					amount: formatExact(formatDecimal(discount))
				}
			]
		: [];
	const rounding = roundingOf(stop.paid_total, effective, stop.currency);
	if (rounding === null) return steps;
	return [
		...steps,
		{ label: m.stop_effective(), hint: calculated, amount: formatExact(effective) },
		{
			label: rounding.small ? m.detail_rounding() : m.detail_difference(),
			hint: rounding.more ? m.detail_more_paid() : m.detail_less_paid(),
			amount: rounding.amount
		}
	];
}

/** The consumption, or why there is none, for the pill in a row. */
export function stopStatus(stop: FuelStop): { kind: 'value' | 'partial'; text: string } {
	const reason = noConsumption(stop);
	return reason === null
		? { kind: 'value', text: `${formatConsumption(stop.consumption.l_per_100km ?? '')} L/100 km` }
		: { kind: 'partial', text: reason.short };
}
