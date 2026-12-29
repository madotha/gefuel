import { beforeAll, describe, expect, it } from 'vitest';
import { setLocale } from '#lib/paraglide/runtime.js';
import type { StatPeriod } from '#lib/api/client.ts';
import { frameOf, heights, monthTicks, named, placeOf, thinned } from './axis.ts';

beforeAll(() => void setLocale('de', { reload: false }));

describe('the edges and names of a chart', () => {
	it('has round values with everything between them', () => {
		expect(heights([5.4, 6.9])).toEqual([5, 5.5, 6, 6.5, 7]);
		expect(heights([4.9, 14.2])).toEqual([0, 5, 10, 15]);
		expect(heights([1.61, 1.94])).toEqual([1.6, 1.7, 1.8, 1.9, 2]);
	});

	it('does not make small differences look large, and never goes below zero', () => {
		const marks = heights([6.0, 6.1]);
		expect(marks[marks.length - 1] - marks[0]).toBeGreaterThanOrEqual(1.2);
		expect(heights([0, 0.1])[0]).toBe(0);
		expect(heights([6])[0]).toBeLessThan(6);
	});

	it('names months where they begin, and the new year by its number', () => {
		const ticks = monthTicks('2025-12-28', '2026-12-28', 5);
		expect(ticks.map(({ label }) => label)).toEqual(['2026', 'Apr', 'Jul', 'Okt']);
		expect(ticks[0].place).toBeCloseTo(4 / 365);
		// Inside one year the month is enough.
		expect(monthTicks('2026-01-01', '2026-12-28', 6)[0].label).toBe('Jan');
	});

	it('names the first and the last day of a few weeks, and a single day once', () => {
		expect(monthTicks('2026-12-03', '2026-12-28', 5)).toEqual([
			{ place: 0, label: '3. Dez.' },
			{ place: 1, label: '28. Dez.' }
		]);
		expect(monthTicks('2026-12-03', '2026-12-03', 5)).toEqual([{ place: 0.5, label: '3. Dez.' }]);
	});

	it('keeps a date inside the drawing, and the last of many names', () => {
		expect(placeOf('2027-01-01', '2026-01-01', '2026-12-31')).toBe(1);
		expect(thinned([1, 2, 3, 4, 5, 6, 7], 4)).toEqual([1, 3, 5, 7]);
		expect(thinned([1, 2], 4)).toEqual([1, 2]);
	});
});

describe('the dates a chart over time spans', () => {
	const period = (more: Partial<StatPeriod> = {}): StatPeriod => ({
		name: '12m',
		year: null,
		today: '2026-12-28',
		span: { from: '2025-12-28', to: '2026-12-28' },
		compared: null,
		running: false,
		grain: 'entries',
		stops: { from: '2023-02-01', to: '2026-12-20' },
		years: [2026],
		...more
	});

	it('begins with the period, or with the first stop where that is later, and ends today', () => {
		expect(frameOf(period(), '2026-12-20')).toEqual({ from: '2025-12-28', to: '2026-12-28' });
		const late = period({ stops: { from: '2026-06-01', to: '2026-12-20' } });
		expect(frameOf(late, '2026-12-20').from).toBe('2026-06-01');
	});

	it('ends with the period of a past year, and with a stop that is dated later than today', () => {
		const year = period({ name: null, year: 2025, span: { from: '2025-01-01', to: '2025-12-31' } });
		expect(frameOf(year, '2025-11-01').to).toBe('2025-12-31');
		expect(frameOf(period(), '2027-01-05').to).toBe('2027-01-05');
	});
});

describe('the names beside the height of a chart', () => {
	it('have the decimals of the finest one', () => {
		expect(named([1.61, 1.94]).map(({ label }) => label)).toEqual([
			'1,6',
			'1,7',
			'1,8',
			'1,9',
			'2,0'
		]);
		expect(named([1.8, 1.82]).map(({ label }) => label)).toEqual([
			'1,7',
			'1,8',
			'1,9',
			'2,0',
			'2,1'
		]);
	});
});
