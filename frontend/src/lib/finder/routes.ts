import type { DeviceKind } from '#lib/pwa/device.ts';
import type { Point } from '#lib/map/spots.ts';

/**
 * The way out of the app: plain links to a map app, and to OpenStreetMap. They carry where the station is and nothing of the
 * user; what they open is the user's own tap.
 */

export type MapApp = 'apple' | 'google' | 'other';

/** Which apps are offered: `geo:` links open nothing on an iPhone, and on a computer hardly ever. */
export const appsOf = (device: DeviceKind): MapApp[] =>
	device === 'android' ? ['google', 'other'] : ['apple', 'google'];

const query = (values: Record<string, string>) => String(new URLSearchParams(values));

/** The way to a station, from wherever the user is. */
export function routeTo(app: MapApp, { lat, lon }: Point): string {
	const place = `${lat},${lon}`;
	// Apple's older form: also the versions of iOS before 18.4 know it.
	if (app === 'apple') return `https://maps.apple.com/?${query({ daddr: place, dirflg: 'd' })}`;
	if (app === 'google')
		return `https://www.google.com/maps/dir/?${query({ api: '1', destination: place, travelmode: 'driving' })}`;
	return `geo:${place}?q=${place}`;
}

/** A search in a map app, for where Gefuel knows no stations. */
export function searchIn(app: MapApp, words: string): string {
	if (app === 'apple') return `https://maps.apple.com/?${query({ q: words })}`;
	if (app === 'google')
		return `https://www.google.com/maps/search/?${query({ api: '1', query: words })}`;
	return `geo:0,0?q=${encodeURIComponent(words)}`;
}

/** The station in OpenStreetMap, e.g. for `node/1`. */
export const osmPage = (osmId: string): string => `https://www.openstreetmap.org/${osmId}`;

/** A new note for the volunteers there, at the station. */
export const osmNote = ({ lat, lon }: Point): string =>
	`https://www.openstreetmap.org/note/new#map=18/${lat}/${lon}`;
