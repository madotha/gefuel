import type { MapArea, MapStation, Station } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { distanceM } from '#lib/stops/nearby.ts';
import type { StationValues } from '#lib/stops/stations.ts';

/** Decimal strings of the API. */
export interface Point {
	lat: string;
	lon: string;
}

/** One station on the map and in the list: one of the vehicle's, one of OpenStreetMap, or the same in both. */
export interface Spot {
	key: string;
	/** Its own name and visits: then this is one of the vehicle's stations. */
	station: Station | null;
	map: MapStation | null;
	/** One of the vehicle's stations without an ID lies within about 100 m: only the user knows whether it is this one. */
	close: Station | null;
	at: Point;
}

/** Closer than this a new pin may be a station that is known already (as on the server). */
export const CLOSE_M = 100;
/** The largest area the server takes, in degrees each way. */
const AREA_DEGREES = 6;

const placeOf = ({ lat, lon }: Station): Point | null => (lat && lon ? { lat, lon } : null);
const keyOf = (station: Station) =>
	station.osm_id ?? `${station.name}|${station.lat}|${station.lon}`;

const fromMap = (map: MapStation, station: Station | null): Spot => ({
	key: map.osm_id,
	station,
	map,
	close: map.own && !map.own.same ? map.own.station : null,
	at: { lat: map.lat, lon: map.lon }
});

/**
 * The vehicle's stations and those of the map as one list, the vehicle's first. A station that is in both is one entry,
 * also when nobody has said yet whether it is the same (`close`): no two pins side by side.
 */
export function merge(own: readonly Station[], found: readonly MapStation[]): Spot[] {
	const known = new Map(own.map((station) => [keyOf(station), station]));
	const mine: Spot[] = [];
	const others: Spot[] = [];
	for (const map of found) {
		const key = known.has(map.osm_id) ? map.osm_id : map.own ? keyOf(map.own.station) : '';
		const station = known.get(key) ?? (map.own?.same ? map.own.station : undefined);
		if (station) {
			mine.push(fromMap(map, station));
			known.delete(key);
		} else others.push(fromMap(map, null));
	}
	for (const [key, station] of known) {
		const at = placeOf(station);
		if (at) mine.push({ key, station, map: null, close: null, at });
	}
	return [...mine, ...others];
}

export const distanceTo = (spot: Spot, from: Point): number => distanceM(spot.at, from);
export const byDistance = (spots: readonly Spot[], from: Point): Spot[] =>
	[...spots].sort((a, b) => distanceTo(a, from) - distanceTo(b, from));

/** The name on the map; one without a name is named after its place. */
export function mapName({ name, town, nearby }: MapStation): string {
	if (name) return name;
	const place = town ?? nearby;
	return place ? m.map_unnamed_at({ place }) : m.map_unnamed();
}

/** The user's own name wins. */
export const spotName = ({ station, map }: Spot): string =>
	station?.name ?? (map ? mapName(map) : '');

/** "Hauptstrasse 12, 8000 Musterwil", else the place next to it. */
export function addressOf(map: MapStation | null): string {
	if (!map) return '';
	const town = [map.postcode, map.town].filter(Boolean).join(' ');
	const address = [map.street, town].filter(Boolean).join(', ');
	if (map.town || !map.nearby) return address;
	return [address, m.map_near({ place: map.nearby })].filter(Boolean).join(', ');
}

/** The station's name in the map, when the vehicle has another one for it. */
export function otherMapName({ station, map, close }: Spot): string | null {
	if (!station || !map?.name || close || station.name === map.name) return null;
	return map.name;
}

/** What goes into the form. `name`: another one than the station has. */
export const valuesOfSpot = (spot: Spot, name = spotName(spot)): StationValues => ({
	// The API's limit for the name of a station.
	station_name: [...name.trim()].slice(0, 100).join(''),
	station_lat: spot.at.lat,
	station_lon: spot.at.lon,
	station_osm_id: spot.map?.osm_id ?? spot.station?.osm_id ?? ''
});

/** The known station a pin at this place may be: the nearest within `CLOSE_M`. */
export function closest(spots: readonly Spot[], pin: Point): Spot | null {
	const [first] = byDistance(spots, pin);
	return first && distanceTo(first, pin) <= CLOSE_M ? first : null;
}

/** The place of the newest stop that has one: where the map starts without a location. */
export function lastPlace(own: readonly Station[]): Point | null {
	const [newest] = own.filter(placeOf).sort((a, b) => b.last_visit.localeCompare(a.last_visit));
	return newest ? placeOf(newest) : null;
}

/** Degrees as the API takes them. */
export const degrees = (value: number): string => String(Number(value.toFixed(6)));

/** The square with this many kilometres to each side; to the east and west less when the server would not take it. */
export function areaAround({ lat, lon }: Point, km: number): MapArea {
	const [y, x] = [Number(lat), Number(lon)];
	const most = AREA_DEGREES / 2 - 0.001;
	const up = Math.min(most, km / 111.2);
	const side = Math.min(most, up / Math.max(0.1, Math.cos((y * Math.PI) / 180)));
	return areaOf(y - up, x - side, y + up, x + side) as MapArea;
}

/** Null: too large to tell stations apart, or to ask for them. */
export function areaOf(south: number, west: number, north: number, east: number): MapArea | null {
	const within = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value));
	const [s, w, n, e] = [within(south, 90), within(west, 180), within(north, 90), within(east, 180)];
	if (n - s > AREA_DEGREES || e - w > AREA_DEGREES) return null;
	return { south: degrees(s), west: degrees(w), north: degrees(n), east: degrees(e) };
}
