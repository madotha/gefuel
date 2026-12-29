import { beforeAll, describe, expect, it } from 'vitest';
import type { StatPeriod } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { comparedText, periodOf, periodQuery, spanText } from './period.ts';
import { compareRate, compareSum } from './view.ts';

const today = '2026-12-28';
/** The last 12 months of a vehicle that is logged since 2023. */
const period = (more: Partial<StatPeriod> = {}): StatPeriod => ({
	name: '12m',
	year: null,
	today,
	span: { from: '2025-12-28', to: today },
	compared: { from: '2024-12-28', to: '2025-12-27' },
	running: false,
	grain: 'months',
	stops: { from: '2023-02-01', to: '2026-12-20' },
	years: [2026, 2025, 2024, 2023],
	...more
});
const running = period({
	name: null,
	year: 2026,
	running: true,
	span: { from: '2026-01-01', to: '2026-12-31' },
	compared: { from: '2025-01-01', to: '2025-12-28' }
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the period in the address', () => {
	it('is read and written the same way, and the last 12 months need no word', () => {
		for (const [query, meant] of [
			['', '12m'],
			['?period=3m', '3m'],
			['?period=all', 'all'],
			['?year=2025', 2025]
		] as const) {
			expect(periodOf(new URLSearchParams(query)), query).toBe(meant);
			expect(periodQuery(meant)).toBe(query);
		}
	});

	it('without sense is the last 12 months', () => {
		for (const query of ['?period=5y', '?period=12m', '?year=abc', '?year=25', '?year=0001'])
			expect(periodOf(new URLSearchParams(query)), query).toBe('12m');
	});
});

describe('the dates of a period in words', () => {
	it('end today only while they do', () => {
		expect(spanText(period(), today)).toBe('28. Dez. 2025 bis heute');
		expect(spanText(period(), '2026-12-30')).toBe('28. Dez. 2025 bis 28. Dez. 2026');
	});

	it('begin with the first stop when nothing was logged before', () => {
		const stops = { from: '2026-11-03', to: '2026-12-20' };
		expect(spanText(period({ stops }), today)).toBe('seit 3. Nov. 2026');
		expect(spanText(period({ stops }), '2026-12-30')).toBe('3. Nov. 2026 bis 28. Dez. 2026');
	});

	it('are a year, so far while it runs, or everything since the first stop', () => {
		expect(spanText(running, today)).toBe('2026 bisher');
		expect(spanText({ ...running, year: 2025, running: false }, today)).toBe('2025');
		// A saved answer does not know what came after its day.
		expect(spanText(running, '2027-01-02')).toBe('1. Jan. 2026 bis 28. Dez. 2026');
		const span = { from: '2023-02-01', to: today };
		expect(spanText(period({ name: 'all', span, compared: null }), today)).toBe(
			'seit 1. Feb. 2023'
		);
	});

	it('are not "since" when the vehicle was archived', () => {
		const span = { from: '2023-02-01', to: '2026-09-10' };
		const stops = { from: '2023-02-01', to: '2026-08-20' };
		expect(spanText(period({ name: 'all', span, stops, compared: null }), today)).toBe(
			'1. Feb. 2023 bis 10. Sept. 2026'
		);
		expect(spanText(period({ stops }), today)).toBe('28. Dez. 2025 bis heute');
	});
});

describe('the comparison', () => {
	const rate = (
		verdict: Parameters<typeof compareRate>[1],
		now: string | null,
		before: string | null
	) => compareRate(period(), verdict, { now, before, digits: 1 });

	it('has words only for a verdict of the server', () => {
		expect(rate('less', '6.00', '6.24')).toEqual({
			label: '12 Monate davor',
			value: '6,2',
			words: '0,2 weniger'
		});
		expect(rate('more', '6.24', '6.00')?.words).toBe('0,2 mehr');
		expect(rate('same', '6.10', '6.00')?.words).toBe('etwa gleich');
		for (const none of ['too_little', null, undefined] as const) {
			expect(rate(none, '6.00', '9.00')?.value).toBe('9,0');
			expect(rate(none, '6.00', '9.00')?.words).toBeUndefined();
		}
	});

	it('gives the difference of the numbers as they are shown, and none that is shown as 0', () => {
		// 6.04 and 6.16 are 6.0 and 6.2 on the page.
		expect(rate('less', '6.04', '6.16')?.words).toBe('0,2 weniger');
		expect(rate('less', '2.00', '2.04')?.words).toBe('etwas weniger');
		expect(rate('more', '2.04', '2.00')?.words).toBe('etwas mehr');
	});

	it('needs both numbers', () => {
		expect(rate('less', null, '6.00')).toBeNull();
		expect(rate(null, '6.00', null)).toBeNull();
	});

	it('names the span', () => {
		expect(comparedText(period({ name: '3m' }))).toBe('Dieselben 3 Monate im Vorjahr');
		expect(comparedText(running)).toBe('2025 bis 28. Dez.');
		// The year of the archive: over, and still only a part of a year.
		expect(comparedText({ ...running, running: false })).toBe('2025 bis 28. Dez.');
		const compared = { from: '2025-01-01', to: '2025-12-31' };
		expect(comparedText({ ...running, running: false, compared })).toBe('2025');
	});

	it('leaves out sums when logging began inside the span before; a mean stands with that date', () => {
		const cut = period({ stops: { from: '2025-02-03', to: '2026-12-20' } });
		const values = { now: '1200.00', before: '900.00', digits: 2, unit: 'CHF' };
		expect(compareSum(period(), values)).toEqual({ label: '12 Monate davor', value: '900,00 CHF' });
		expect(compareSum(cut, values)).toBeNull();
		// Since the very first day: nothing is missing.
		const whole = period({ stops: { from: '2024-12-28', to: '2026-12-20' } });
		expect(compareSum(whole, values)).not.toBeNull();
		expect(compareRate(cut, 'less', { now: '6.0', before: '6.4', digits: 1 })?.label).toBe(
			'12 Monate davor (erfasst seit 3. Feb. 2025)'
		);
	});
});
