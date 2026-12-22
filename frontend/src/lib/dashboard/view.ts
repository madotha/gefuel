import type { VehicleSummary } from '#lib/api/client.ts';
import { decimalsOf, formatFixed, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';

/** What the dashboard shows, as texts. Numbers come from the server; nothing is calculated here but days. */

export interface Shown {
	value: string;
	unit?: string;
	note?: string;
	/** Read instead of `value` where that is a dash. */
	spoken?: string;
}

export interface DashboardView {
	last: {
		id: string;
		date: string;
		amount: string;
		currency: string;
		stats: { label: string; value: string; unit?: string; spoken?: string }[];
	};
	consumption: Shown;
	cost: Shown;
	since: Shown;
	recent: Shown;
	/** None below two prices: one point is no line. */
	prices: { note: string; values: number[]; description: string } | null;
}

/** The date of the device, `YYYY-MM-DD`. */
export function localDate(now: Date = new Date()): string {
	const two = (n: number) => String(n).padStart(2, '0');
	return `${String(now.getFullYear()).padStart(4, '0')}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

const midnight = (date: string) => Date.parse(`${date}T00:00:00Z`);

/** Whole days from one local date to another; a stop dated tomorrow (another time zone) is today. */
export const daysBetween = (from: string, to: string): number =>
	Math.max(0, Math.round((midnight(to) - midnight(from)) / 86_400_000));

const dateText = (date: string, options: Intl.DateTimeFormatOptions, locale: string) =>
	new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' }).format(midnight(date));

/** "12. Dez.", with the year only when it is not the current one. */
export const shortDate = (date: string, today: string, locale: string): string =>
	dateText(
		date,
		{
			day: 'numeric',
			month: 'short',
			...(date.slice(0, 4) === today.slice(0, 4) ? {} : { year: 'numeric' })
		},
		locale
	);

const DASH = '–';
/** No line break inside the unit. */
const PER_100_KM = 'L/100\u00a0km';

/** Null while the vehicle has no stop. */
export function dashboardView(
	summary: VehicleSummary,
	locale: string = regionLocale()
): DashboardView | null {
	const { last_stop: last, averages, last_30_days: recent, recent_prices: prices } = summary;
	if (!last) return null;
	const today = averages.to;
	const number = (value: string, digits?: number) => formatFixed(value, digits, locale);
	const date = (value: string) => shortDate(value, today, locale);

	const average = (value: string | null | undefined, unit: string, digits: number): Shown =>
		value == null
			? { value: DASH, spoken: m.home_no_value(), note: m.home_needs_two_full() }
			: {
					value: number(value, digits),
					unit,
					note:
						averages.full_period || !averages.from
							? m.home_period_year()
							: m.home_period_since({
									month: dateText(averages.from, { month: 'long', year: 'numeric' }, locale)
								})
				};
	const days = daysBetween(last.local_date, today);
	const consumption = last.consumption.l_per_100km;

	return {
		last: {
			id: last.id,
			date: date(last.local_date),
			amount: number(last.paid_total),
			currency: last.currency,
			stats: [
				{
					label: last.is_full ? m.home_full_tank() : m.home_partial_fill(),
					value: number(last.volume_l, Math.max(2, decimalsOf(last.volume_l))),
					unit: 'L'
				},
				{
					label: m.home_price_per_l(),
					// The price paid, like in the history: it belongs to the amount above (coupon, typed amount).
					value: number(last.paid_price_per_l),
					unit: `${last.currency}/L`
				},
				consumption == null
					? { label: m.home_consumption(), value: DASH, spoken: m.home_no_value() }
					: { label: m.home_consumption(), value: number(consumption, 1), unit: PER_100_KM }
			]
		},
		consumption: average(averages.l_per_100km, PER_100_KM, 1),
		// The server gives 2 decimals; a currency without decimals shows none.
		cost: average(
			averages.cost_per_100km,
			summary.currency,
			Math.min(2, decimalsOf(recent.paid_total))
		),
		since:
			days === 0
				? { value: m.home_today() }
				: { value: number(String(days)), unit: days === 1 ? m.home_day() : m.home_days() },
		recent: { value: number(recent.paid_total), unit: summary.currency },
		prices:
			prices.length < 2
				? null
				: {
						note: m.home_prices_note({
							count: String(prices.length),
							currency: prices[0].currency
						}),
						// Only for drawing the line.
						values: prices.map((price) => Number(price.price_per_l)),
						description: m.home_prices_spoken({
							currency: prices[0].currency,
							prices: prices
								.map((price) =>
									m.home_price_on({
										price: number(price.price_per_l),
										date: date(price.local_date)
									})
								)
								.join(', ')
						})
					}
	};
}

/**
 * Stands in while the numbers load: usual lengths, so the cards have the size they will have. Never visible, and
 * hidden from screen readers (Dashboard.svelte).
 */
export function placeholderView(currency: string): DashboardView {
	const average = (value: string, unit: string) => ({ value, unit, note: m.home_period_year() });
	return {
		last: {
			id: '',
			date: '00.',
			amount: '00.00',
			currency,
			stats: [
				{ label: m.home_full_tank(), value: '00.00', unit: 'L' },
				{ label: m.home_price_per_l(), value: '0.000', unit: `${currency}/L` },
				{ label: m.home_consumption(), value: '0.0', unit: PER_100_KM }
			]
		},
		consumption: average('0.0', PER_100_KM),
		cost: average('00.00', currency),
		since: { value: '0', unit: m.home_days() },
		recent: { value: '000.00', unit: currency },
		prices: { note: m.home_prices_note({ count: '6', currency }), values: [], description: '' }
	};
}
