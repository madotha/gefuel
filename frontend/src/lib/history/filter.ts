import type { FuelStop, StopFilter } from '#lib/api/client.ts';

/** Which stops the history shows: a year (null: all) and a searched text. It stands in the address. */
export type Filter = Required<StopFilter>;

export const NO_FILTER: Filter = { year: null, text: '' };

const tidy = (text: string): string => text.trim().replace(/\s+/g, ' ');

export const isFiltered = ({ year, text }: Filter): boolean => year !== null || tidy(text) !== '';

/** The filter in an address; what is no year is left out. */
export function filterOf(query: Pick<URLSearchParams, 'get'>): Filter {
	const year = query.get('year') ?? '';
	return { year: /^\d{4}$/.test(year) ? Number(year) : null, text: tidy(query.get('q') ?? '') };
}

/** The same filter as the end of an address ("?year=2026&q=..."), or nothing. */
export function searchOf(filter: Filter): string {
	const query = new URLSearchParams();
	if (filter.year !== null) query.set('year', String(filter.year));
	const text = tidy(filter.text);
	if (text !== '') query.set('q', text);
	return query.size === 0 ? '' : `?${query}`;
}

/** The years to choose from, newest first; a year from the address is among them although it has no stops. */
export const yearChoices = (years: readonly number[], chosen: number | null): number[] =>
	[...new Set(chosen === null ? years : [...years, chosen])].sort((a, b) => b - a);

const key = (text: string): string =>
	tidy(text).normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Whether a stop that is only on this device matches; the server has searched the others by the same rule. */
export function matches(
	stop: Pick<FuelStop, 'local_date' | 'station_name' | 'note' | 'tags'>,
	{ year, text }: Filter
): boolean {
	if (year !== null && stop.local_date.slice(0, 4) !== String(year).padStart(4, '0')) return false;
	const wanted = key(text);
	return [stop.station_name ?? '', stop.note ?? '', ...stop.tags].some((part) =>
		key(part).includes(wanted)
	);
}
