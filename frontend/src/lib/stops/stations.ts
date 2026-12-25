import type { Station } from '#lib/api/client.ts';
import { formatDate } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { StopValues } from './form.ts';

/** The part of a form that names the station. */
export type StationValues = Pick<
	StopValues,
	'station_name' | 'station_lat' | 'station_lon' | 'station_osm_id'
>;

/** How many suggestions the list shows. */
export const SUGGESTIONS = 5;

/** The name without case and repeated spaces: what the server calls the same station. */
export const nameKey = (name: string): string => name.trim().split(/\s+/).join(' ').toLowerCase();

/** A picked station: its name and, when it has them, its place and its ID on the map. */
export const pick = (station: Station): StationValues => ({
	station_name: station.name,
	station_lat: station.lat && station.lon ? station.lat : '',
	station_lon: station.lat && station.lon ? station.lon : '',
	station_osm_id: station.osm_id ?? ''
});

/**
 * The name was typed. The coordinates belong to the station they came from (`pinnedAs`: its `nameKey`); another
 * name drops them, and so does an empty field. The same name with other case or spaces keeps them.
 */
export function typeName(
	current: StationValues,
	typed: string,
	pinnedAs: string | null
): StationValues {
	const other = typed.trim() === '' || (pinnedAs !== null && nameKey(typed) !== pinnedAs);
	return other
		? { station_name: typed, station_lat: '', station_lon: '', station_osm_id: '' }
		: { ...current, station_name: typed };
}

/** What tells equal names apart: how often and when. */
export const visitsText = ({ visits, last_visit }: Station): string =>
	visits === 1
		? m.station_visits_one({ date: formatDate(last_visit) })
		: m.station_visits({ count: String(visits), date: formatDate(last_visit) });

export const countText = (count: number): string =>
	count === 1 ? m.station_count_one() : m.station_count({ count: String(count) });
