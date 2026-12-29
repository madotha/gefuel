import type { MapArea } from '#lib/api/client.ts';
import { areaAround, areaOf, distanceTo, type Point, type Spot } from '#lib/map/spots.ts';
import { EXACT_M } from '#lib/stops/nearby.ts';

/**
 * What the page asks the server for. The exact location stays in the page: the server gets it with two decimals, which is about
 * a kilometre, and every distance is worked out here.
 */

/** How far around the point the list looks, in km to each side: further only while there are hardly any stations. */
export const RINGS_KM = [15, 60, 250] as const;
export const ENOUGH = 5;
/** Own stations that stand before all the others. */
export const OWN_FIRST = 3;
/** This close to a station one is there to fill up. */
export const THERE_M = 300;
/** Less exact than this (metres) a distance is only a rough one. */
export const ROUGH_M = 1000;

const coarse = (degrees: string): string => String(Number(Number(degrees).toFixed(2)));

export const rounded = ({ lat, lon }: Point): Point => ({ lat: coarse(lat), lon: coarse(lon) });

/** The square around the point, of which the server learns the rounded middle. */
export const boxAround = (point: Point, km: number): MapArea => areaAround(rounded(point), km);

/**
 * The part of the map that is shown, for the server: its edges moved outwards to whole hundredths of a degree, so that
 * they say no more than the middle, which is the rounded location until the user moves the map. Null: too large.
 */
export function coarseView({ south, west, north, east }: MapArea): MapArea | null {
	const down = (degrees: string) => Math.floor(Number(degrees) * 100) / 100;
	const up = (degrees: string) => Math.ceil(Number(degrees) * 100) / 100;
	return areaOf(down(south), down(west), up(north), up(east));
}

/** The first area lies in the second one. */
export const inside = (area: MapArea, box: MapArea): boolean =>
	Number(area.south) >= Number(box.south) &&
	Number(area.west) >= Number(box.west) &&
	Number(area.north) <= Number(box.north) &&
	Number(area.east) <= Number(box.east);

export const holds = (area: MapArea, { lat, lon }: Point): boolean =>
	inside({ south: lat, north: lat, west: lon, east: lon }, area);

/** What the list is about, nearest first: the stations of the area, and of the vehicle's own ones those that are as near. */
export const nearby = (sorted: readonly Spot[], from: Point, km: number): Spot[] =>
	sorted.filter((spot) => spot.map !== null || distanceTo(spot, from) <= km * 1000);

/** The nearest own ones among them. */
export const ownFirst = (nearby: readonly Spot[]): Spot[] =>
	nearby.filter(({ station }) => station !== null).slice(0, OWN_FIRST);

/** The user stands at the station, as far as the device knows its place well enough to say so. */
export const isThere = (spot: Spot, here: Point | null, accuracy: number | null): boolean =>
	here !== null && accuracy !== null && accuracy <= EXACT_M && distanceTo(spot, here) <= THERE_M;
