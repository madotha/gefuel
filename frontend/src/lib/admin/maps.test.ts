import { describe, expect, it } from 'vitest';
import type { MapCountry } from '#lib/api/client.ts';
import { countryState, percentOf, roomFor, sizeText, sortCountries } from './maps.ts';

const country = (values: Partial<MapCountry> = {}): MapCountry => ({
	code: 'CH',
	estimated_bytes: 198_000_000,
	map: null,
	download: null,
	...values
});
const map = { damaged: false, bytes: 198_000_000, data_date: '2026-12-24', max_zoom: 13 };
const running = { state: 'running', done_bytes: 50, total_bytes: 200, error: null } as const;

it('says sizes in MB and GB', () => {
	expect(sizeText(7_557_315, 'de-CH')).toBe('8 MB');
	expect(sizeText(198_400_000, 'de-CH')).toBe('198 MB');
	expect(sizeText(1_440_000_000, 'de-CH')).toBe('1.4 GB');
	expect(sizeText(999_700_000, 'de-DE')).toBe('1,0 GB');
	expect(sizeText(0, 'de-CH')).toBe('0 MB');
});

it('keeps 500 MB free', () => {
	expect(roomFor({ free_bytes: 800_000_000 })).toBe(300_000_000);
	expect(roomFor({ free_bytes: 1 })).toBe(0);
	expect(roomFor({ free_bytes: null })).toBeNull();
});

it('puts the countries in use first, each part by name', () => {
	const sorted = sortCountries([
		country({ code: 'AT' }),
		country({ code: 'CH', map }),
		country({ code: 'BE', download: running })
	]);
	expect(sorted.used.map(({ code }) => code)).toEqual(['BE', 'CH']);
	expect(sorted.others.map(({ code }) => code)).toEqual(['AT']);
});

describe('a country in words', () => {
	const state = (values: Partial<MapCountry>, room: number | null = 1e9) =>
		countryState(country(values), room);

	it('offers what fits', () => {
		expect(state({})).toMatchObject({ text: 'etwa 198 MB', fetch: 'download' });
		expect(state({}, null).fetch).toBe('download');
		expect(state({}, 1e8)).toMatchObject({
			text: 'Zu wenig Platz: braucht 198 MB, frei sind 100 MB.',
			fetch: null
		});
		// The old map goes only after the new one is there, so the server decides.
		expect(state({ map }, 0).fetch).toBe('update');
	});

	it('shows a download, and that the old map stays', () => {
		expect(percentOf(country({ download: running }))).toBe(25);
		expect(state({ download: running }).text).toMatch(/^25 % /);
		expect(state({ download: running }).text).not.toContain('alte Karte');
		expect(state({ download: running, map }).text).toContain('Die alte Karte bleibt');
		expect(state({ download: { ...running, total_bytes: null } }).text).toBe(
			'Der Download beginnt …'
		);
		expect(state({ download: { ...running, state: 'waiting' } }).fetch).toBeNull();
	});

	it('tells what went wrong, and offers it again', () => {
		const failed = (
			error: 'source_unavailable' | 'source_unusable' | 'not_enough_space' | 'cannot_write'
		) => state({ download: { state: 'failed', done_bytes: 0, total_bytes: null, error } });
		const errors = [
			'source_unavailable',
			'source_unusable',
			'not_enough_space',
			'cannot_write'
		] as const;
		expect(new Set(errors.map((error) => failed(error).text)).size).toBe(4);
		expect(failed('cannot_write')).toMatchObject({ bad: true, fetch: 'download' });
		expect(state({ map: { ...map, damaged: true } })).toMatchObject({ bad: true, fetch: 'update' });
	});

	it('cannot fetch a country that was put there by hand', () => {
		expect(state({ map, estimated_bytes: null }).fetch).toBeNull();
	});
});
