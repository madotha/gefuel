import type { VehicleSummary } from '#lib/api/client.ts';
import { decimalsOf, formatFixed, regionLocale } from '#lib/number.ts';
import { isFreeFuel } from '#lib/history/stops.ts';
import { m } from '#lib/paraglide/messages.js';

/** What the card of the last stop shows, as texts. Numbers come from the server. The tiles are in tiles.ts. */

export interface DashboardView {
	last: {
		id: string;
		date: string;
		amount: string;
		currency: string;
		stats: { label: string; value: string; unit?: string; spoken?: string }[];
	};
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

export const dateText = (date: string, options: Intl.DateTimeFormatOptions, locale: string) =>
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
export const PER_100_KM = 'L/100\u00a0km';

/** The last stop as the card shows it. Null while the vehicle has no stop. */
export function dashboardView(
	summary: VehicleSummary,
	locale: string = regionLocale()
): DashboardView | null {
	const { last_stop: last, averages } = summary;
	if (!last) return null;
	const today = averages.to;
	const number = (value: string, digits?: number) => formatFixed(value, digits, locale);
	const date = (value: string) => shortDate(value, today, locale);
	const consumption = last.consumption.l_per_100km;
	const free = isFreeFuel(last);

	return {
		last: {
			id: last.id,
			date: date(last.local_date),
			amount: free ? m.stop_free() : number(last.paid_total),
			currency: free ? '' : last.currency,
			stats: [
				{
					label: last.is_full ? m.home_full_tank() : m.home_partial_fill(),
					value: number(last.volume_l, Math.max(2, decimalsOf(last.volume_l))),
					unit: 'L'
				},
				free
					? { label: m.home_price_per_l(), value: DASH, spoken: m.stop_free() }
					: {
							label: m.home_price_per_l(),
							// The price paid, like in the history: it belongs to the amount above (coupon, typed amount).
							value: number(last.paid_price_per_l),
							unit: `${last.currency}/L`
						},
				consumption == null
					? { label: m.home_consumption(), value: DASH, spoken: m.home_no_value() }
					: { label: m.home_consumption(), value: number(consumption, 1), unit: PER_100_KM }
			]
		}
	};
}

/**
 * Stands in while the numbers load: usual lengths, so the card has the size it will have. Never visible, and hidden from screen
 * readers (Dashboard.svelte).
 */
export function placeholderView(currency: string): DashboardView {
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
		}
	};
}
