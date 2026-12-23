import { describe, expect, it } from 'vitest';
import { filterOf, isFiltered, matches, NO_FILTER, searchOf, yearChoices } from './filter.ts';

describe('the filter in the address', () => {
	it('goes there and back', () => {
		for (const filter of [
			NO_FILTER,
			{ year: 2026, text: '' },
			{ year: null, text: 'Tank & Rast 100 %' },
			{ year: 2025, text: 'süd' }
		])
			expect(filterOf(new URLSearchParams(searchOf(filter)))).toEqual(filter);
		expect(searchOf(NO_FILTER)).toBe('');
		expect(searchOf({ year: null, text: '  a   b ' })).toBe('?q=a+b');
	});

	it('ignores what is no year', () => {
		for (const year of ['', 'x', '20', '-2026', '2026.5'])
			expect(filterOf(new URLSearchParams({ year })).year).toBeNull();
		expect(isFiltered({ year: null, text: '  ' })).toBe(false);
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
	const has = (text: string, year: number | null = null) => matches(stop, { year, text });
	expect(has('')).toBe(true);
	expect(has('SUD')).toBe(true);
	expect(has('tankstelle süd')).toBe(true);
	expect(has('ferien', 2026)).toBe(true);
	expect(has('ferien', 2025)).toBe(false);
	expect(has('nord')).toBe(false);
});
