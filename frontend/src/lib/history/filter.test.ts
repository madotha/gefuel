import { describe, expect, it } from 'vitest';
import {
	filterOf,
	isFiltered,
	matches,
	NO_FILTER,
	searchOf,
	stationQuery,
	yearChoices
} from './filter.ts';

const STOP = '01980000-0000-7000-8000-000000000001';

describe('the filter in the address', () => {
	it('goes there and back', () => {
		for (const filter of [
			NO_FILTER,
			{ ...NO_FILTER, year: 2026, text: '' },
			{ ...NO_FILTER, year: null, text: 'Tank & Rast 100 %' },
			{ ...NO_FILTER, year: 2025, text: 'süd' },
			{ year: 2025, text: 'süd', station: STOP }
		])
			expect(filterOf(new URLSearchParams(searchOf(filter)))).toEqual(filter);
		expect(searchOf(NO_FILTER)).toBe('');
		expect(searchOf({ ...NO_FILTER, year: null, text: '  a   b ' })).toBe('?q=a+b');
	});

	it('ignores what is no year', () => {
		for (const year of ['', 'x', '20', '-2026', '2026.5'])
			expect(filterOf(new URLSearchParams({ year })).year).toBeNull();
		expect(isFiltered({ ...NO_FILTER, year: null, text: '  ' })).toBe(false);
	});

	it('names a station by a stop there, and nothing that is no ID', () => {
		expect(stationQuery(STOP)).toBe(`?station=${STOP}`);
		expect(stationQuery(STOP, 2026)).toBe(`?year=2026&station=${STOP}`);
		expect(isFiltered({ ...NO_FILTER, station: STOP })).toBe(true);
		expect(filterOf(new URLSearchParams({ station: 'x' })).station).toBeNull();
	});

	it('offers the year of the address although it has no stops', () => {
		expect(yearChoices([2026, 2024], 2025)).toEqual([2026, 2025, 2024]);
		expect(yearChoices([2026, 2025], 2025)).toEqual([2026, 2025]);
	});
});

it('searches the stops on this device like the server', () => {
	const stop = {
		local_date: '2026-03-08',
		station_name: 'Tankstelle  Süd',
		note: null,
		tags: ['Ferien']
	};
	const has = (text: string, year: number | null = null) =>
		matches(stop, { ...NO_FILTER, year, text });
	expect(has('')).toBe(true);
	expect(has('SUD')).toBe(true);
	expect(has('tankstelle süd')).toBe(true);
	expect(has('ferien', 2026)).toBe(true);
	expect(has('ferien', 2025)).toBe(false);
	expect(has('nord')).toBe(false);

	// Of a station this device knows the name, once the server has said it.
	const at = (name: string | null) => matches(stop, { ...NO_FILTER, station: STOP }, name);
	expect(at('Tankstelle Süd')).toBe(true);
	expect(at('Tankstelle')).toBe(false);
	expect(at(null)).toBe(false);
});
