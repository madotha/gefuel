import type { Station } from '#lib/api/client.ts';
import { formatFixed, regionLocale } from '#lib/number.ts';
import { SUGGESTIONS } from './stations.ts';

/**
 * "Nearby" in the form for a new stop: which of the vehicle's stations are near, and whether the phone's place may be
 * saved with a typed name. All of it is worked out on the device; the location goes nowhere before the stop is saved.
 */

/** How far a station may be to count as nearby, in metres. */
export const NEARBY_M = 5000;
/** A location less exact than this (metres) is not saved as a station's place. */
export const EXACT_M = 200;
/** A stop further away in time than this from the moment of the location was somewhere else. */
export const SAME_TIME_MS = 3_600_000;
/** How many stations are compared: the most the server answers. */
export const COMPARED = 100;

/** Where the phone was, as the API writes coordinates, and when. */
export interface PhonePlace {
	lat: string;
	lon: string;
	/** Metres. */
	accuracy: number;
	/** Milliseconds since 1970. */
	at: number;
}

export interface NearStation {
	station: Station;
	/** Metres; for the screen only. */
	distance: number;
}

const EARTH_M = 6_371_000;
const radians = (degrees: number) => (degrees * Math.PI) / 180;

/** Metres between two places as the crow flies (haversine). */
export function distanceM(
	a: { lat: string; lon: string },
	b: { lat: string; lon: string }
): number {
	const [latA, latB] = [radians(Number(a.lat)), radians(Number(b.lat))];
	const lon = radians(Number(b.lon) - Number(a.lon));
	const h =
		Math.sin((latB - latA) / 2) ** 2 + Math.cos(latA) * Math.cos(latB) * Math.sin(lon / 2) ** 2;
	return 2 * EARTH_M * Math.asin(Math.min(1, Math.sqrt(h)));
}

/** The nearest stations within `NEARBY_M`, the nearest first. One without a place cannot be compared. */
export function nearest(
	stations: readonly Station[],
	from: { lat: string; lon: string }
): NearStation[] {
	return stations
		.flatMap((station) => {
			const { lat, lon } = station;
			return lat && lon ? [{ station, distance: distanceM(from, { lat, lon }) }] : [];
		})
		.filter(({ distance }) => distance <= NEARBY_M)
		.sort((a, b) => a.distance - b.distance)
		.slice(0, SUGGESTIONS);
}

/**
 * Whether the phone's place is the place of the stop. The stop's time (`YYYY-MM-DDTHH:mm`) is compared with the moment of
 * the location and not with the clock, so the answer stays the same however long the form is open, and a repeated send is
 * the same request.
 */
export function judge(
	place: Pick<PhonePlace, 'accuracy' | 'at'>,
	occurredAt: string
): 'ok' | 'inexact' | 'time' {
	// Written so that a missing number is a no.
	if (!(place.accuracy <= EXACT_M)) return 'inexact';
	return Math.abs(new Date(occurredAt).getTime() - place.at) <= SAME_TIME_MS ? 'ok' : 'time';
}

/** "120 m", from a kilometre on "1.3 km". */
export function distanceText(metres: number, locale: string = regionLocale()): string {
	const tens = Math.round(metres / 10) * 10;
	return tens < 1000 ? `${tens} m` : `${formatFixed(String(metres / 1000), 1, locale)} km`;
}
