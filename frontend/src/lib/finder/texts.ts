import type { Station } from '#lib/api/client.ts';
import { formatExact } from '#lib/history/stops.ts';
import { formatDate } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { distanceText } from '#lib/stops/nearby.ts';
import { visitsText } from '#lib/stops/stations.ts';
import { fuelName } from '#lib/vehicles/vehicles.ts';
import type { MapApp } from './routes.ts';

/** "1,74 CHF/l"; with the fuel when it was not the vehicle's. Null: stored on the device by a release that did not know it. */
export function priceText(station: Station): string | null {
	const { last_price_per_l: price, last_currency: currency } = station as Partial<Station>;
	if (!price || !currency) return null;
	const text = `${formatExact(price)} ${currency}/${m.unit_litre()}`;
	const fuel = station.last_fuel_type;
	return fuel ? `${text} (${fuelName(fuel, station.last_fuel_type_other)})` : text;
}

/** Below the name of an own station whose distance stands beside it. */
export function lastPriceText(station: Station): string {
	const price = priceText(station);
	// Not the last visit: that one may have been free.
	return price && station.last_price_date
		? m.finder_price_on({ price, date: formatDate(station.last_price_date) })
		: visitsText(station);
}

/** The same without a distance: how often, when, and the price. */
export const visitsAndPrice = (station: Station): string =>
	[visitsText(station), priceText(station)].filter(Boolean).join(' · ');

/** `rough`: the device knows its place only roughly. */
export const awayText = (metres: number, rough: boolean): string =>
	rough ? m.finder_about({ distance: distanceText(metres) }) : distanceText(metres);

export const appName = (app: MapApp): string =>
	app === 'apple'
		? m.finder_app_apple()
		: app === 'google'
			? m.finder_app_google()
			: m.finder_app_other();
