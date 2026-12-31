import type { FuelStop, StopFilter } from '#lib/api/client.ts';

/** Which stops the history shows: a year (null: all), a searched text and the station of a stop (null: any). It stands in the address. */
export type Filter = Required<StopFilter>;

export const NO_FILTER: Filter = { year: null, text: '', station: null };

const tidy = (text: string): string => text.trim().replace(/\s+/g, ' ');

export const isFiltered = ({ year, text, station }: Filter): boolean =>
	year !== null || tidy(text) !== '' || station !== null;

const UUID = /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i;

/** The filter in an address; what is no year and no ID is left out. */
export function filterOf(query: Pick<URLSearchParams, 'get'>): Filter {
	const year = query.get('year') ?? '';
	const station = query.get('station') ?? '';
	return {
		year: /^\d{4}$/.test(year) ? Number(year) : null,
		text: tidy(query.get('q') ?? ''),
		station: UUID.test(station) ? station : null
	};
}

/** The same filter as the end of an address ("?year=2026&q=..."), or nothing. */
export function searchOf(filter: Filter): string {
	const query = new URLSearchParams();
	if (filter.year !== null) query.set('year', String(filter.year));
	const text = tidy(filter.text);
	if (text !== '') query.set('q', text);
	if (filter.station !== null) query.set('station', filter.station);
	return query.size === 0 ? '' : `?${query}`;
}

/** The years to choose from, newest first; a year from the address is among them although it has no stops. */
export const yearChoices = (years: readonly number[], chosen: number | null): number[] =>
	[...new Set(chosen === null ? years : [...years, chosen])].sort((a, b) => b - a);

const key = (text: string): string =>
	tidy(text).normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** The stops at the station of this stop, all of them or those of a year. */
export const stationQuery = (stop: string, year: number | null = null): string =>
	searchOf({ ...NO_FILTER, year, station: stop });

/**
 * Whether a stop that is only on this device matches; the server has searched the others by the same rule. Of the station
 * it knows only the name here (`stationName`; null: not known yet).
 */
export function matches(
	stop: Pick<FuelStop, 'local_date' | 'station_name' | 'note' | 'tags'>,
	{ year, text, station }: Filter,
	stationName: string | null = null
): boolean {
	if (year !== null && stop.local_date.slice(0, 4) !== String(year).padStart(4, '0')) return false;
	if (station !== null && (!stationName || key(stop.station_name ?? '') !== key(stationName)))
		return false;
	const wanted = key(text);
	return [stop.station_name ?? '', stop.note ?? '', ...stop.tags].some((part) =>
		key(part).includes(wanted)
	);
}
