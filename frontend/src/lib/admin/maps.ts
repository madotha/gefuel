import type { MapAdministration, MapCountry } from '#lib/api/client.ts';
import { formatDate, formatFixed, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';

/** This much of the disk always stays free on the server. */
const KEPT_FREE = 500_000_000;

/** "198 MB", "1.4 GB": decimal, as the API counts. */
export function sizeText(bytes: number, locale: string = regionLocale()): string {
	const megabytes = Math.max(bytes, 0) / 1_000_000;
	return megabytes < 999.5
		? `${formatFixed(String(megabytes < 10 ? Math.ceil(megabytes) : Math.round(megabytes)), 0, locale)} MB`
		: `${formatFixed((megabytes / 1000).toFixed(1), 1, locale)} GB`;
}

/** What there is for maps; null when the server cannot tell. */
export const roomFor = ({ free_bytes }: Pick<MapAdministration, 'free_bytes'>): number | null =>
	free_bytes == null ? null : Math.max(0, free_bytes - KEPT_FREE);

export function countryName(code: string): string {
	try {
		return new Intl.DisplayNames([getLocale()], { type: 'region' }).of(code) ?? code;
	} catch {
		return code;
	}
}

/** By name; those with a map or a download first and apart. */
export function sortCountries(countries: readonly MapCountry[]): {
	used: MapCountry[];
	others: MapCountry[];
} {
	const name = new Map(countries.map(({ code }) => [code, countryName(code)]));
	const sorted = [...countries].sort((a, b) =>
		(name.get(a.code) ?? '').localeCompare(name.get(b.code) ?? '', getLocale())
	);
	const isUsed = ({ map, download }: MapCountry) => Boolean(map ?? download);
	return { used: sorted.filter(isUsed), others: sorted.filter((country) => !isUsed(country)) };
}

export const isLoading = ({ download }: MapCountry): boolean =>
	download?.state === 'waiting' || download?.state === 'running';

/** 0 to 100; null while the size is not known. */
export function percentOf({ download }: MapCountry): number | null {
	if (!download?.total_bytes) return null;
	return Math.min(100, Math.floor((100 * download.done_bytes) / download.total_bytes));
}

export interface CountryState {
	text: string;
	/** In red: something is wrong. */
	bad: boolean;
	/** What the button does; null: there is nothing to fetch. */
	fetch: 'download' | 'update' | null;
}

/** A country in words. `room`: what is free for maps. */
export function countryState(country: MapCountry, room: number | null): CountryState {
	const { map, download, estimated_bytes: size } = country;
	const fetch = size == null ? null : map ? 'update' : 'download';
	if (download?.state === 'waiting')
		return { text: m.admin_map_waiting(), bad: false, fetch: null };
	if (download?.state === 'running') {
		const percent = percentOf(country);
		const text =
			percent === null
				? m.admin_map_starting()
				: m.admin_map_running({
						percent: String(percent),
						size: sizeText(download.total_bytes ?? 0)
					});
		return {
			text: map && !map.damaged ? `${text}. ${m.admin_map_old_stays()}` : text,
			bad: false,
			fetch: null
		};
	}
	if (download?.state === 'failed') return { text: failureText(download.error), bad: true, fetch };
	if (map?.damaged) return { text: m.admin_map_damaged(), bad: true, fetch };
	if (map) {
		const bytes = sizeText(map.bytes ?? 0);
		const text = map.data_date
			? m.admin_map_there({ size: bytes, date: formatDate(map.data_date) })
			: bytes;
		return { text, bad: false, fetch };
	}
	if (size != null && room !== null && size > room) {
		const text = m.admin_map_too_large({ size: sizeText(size), free: sizeText(room) });
		return { text, bad: false, fetch: null };
	}
	return {
		text: size == null ? '' : m.admin_map_size({ size: sizeText(size) }),
		bad: false,
		fetch
	};
}

function failureText(error: NonNullable<MapCountry['download']>['error']): string {
	switch (error) {
		case 'source_unusable':
			return m.admin_map_error_unusable();
		case 'not_enough_space':
			return m.admin_map_error_space();
		case 'cannot_write':
			return m.admin_map_error_write();
		default:
			return m.admin_map_error_source();
	}
}
