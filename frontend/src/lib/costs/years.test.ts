import { beforeAll, describe, expect, it } from 'vitest';
import type { CostYear, CostYears } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { hasOther, monthBars, partsOf, perMonth, yearOf } from './years.ts';

const nothing = {
	total: '0.00',
	fuel_total: '0.00',
	other_total: '0.00',
	stop_count: 0,
	cost_count: 0,
	volume_l: '0',
	groups: []
};
/** A year with an amount for fuel in some months, and one for the rest in the last of them. */
function yearWith(year: number, fuel: number, months: number[], other = 0): CostYear {
	const last = months.at(-1);
	const money = (value: number) => value.toFixed(2);
	return {
		...nothing,
		year,
		total: money(fuel * months.length + other),
		fuel_total: money(fuel * months.length),
		other_total: money(other),
		stop_count: months.length,
		cost_count: other > 0 ? 1 : 0,
		groups:
			other > 0 ? [{ group: 'upkeep', cost_count: 1, total: money(other), categories: [] }] : [],
		cost_per_km: null,
		fuel: null,
		months: Array.from({ length: 12 }, (_, index) => {
			const here = months.includes(index + 1);
			const rest = here && index + 1 === last ? other : 0;
			return {
				...nothing,
				month: `${year}-${String(index + 1).padStart(2, '0')}`,
				total: money((here ? fuel : 0) + rest),
				fuel_total: money(here ? fuel : 0),
				other_total: money(rest),
				stop_count: here ? 1 : 0,
				cost_count: rest > 0 ? 1 : 0
			};
		})
	};
}
const all = (...years: CostYear[]): CostYears => ({ currency: 'CHF', years });
const today = '2026-04-10';

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Costs"', () => {
	it('shows the year of the address, else the newest', () => {
		const years = all(yearWith(2026, 10, [1]), yearWith(2025, 10, [1]));
		expect(yearOf(years, '2025')?.year).toBe(2025);
		for (const odd of [null, '1999', 'x']) expect(yearOf(years, odd)?.year).toBe(2026);
		expect(yearOf(all(), null)).toBeNull();
	});

	it('is about fuel until there is another cost, in whichever year', () => {
		expect(hasOther(all(yearWith(2026, 10, [1])))).toBe(false);
		expect(hasOther(all(yearWith(2026, 10, [1]), yearWith(2025, 10, [1], 5)))).toBe(true);
	});

	it('has a part for everything with an amount', () => {
		expect(
			partsOf(yearWith(2026, 30, [1, 2], 40)).map(({ name, total, share }) => [name, total, share])
		).toEqual([
			['Tanken', '60.00', 0.6],
			['Unterhalt', '40.00', 0.4]
		]);
		expect(partsOf(yearWith(2026, 0, [1], 40))).toHaveLength(1);
		expect(partsOf(yearWith(2026, 0, [1]))).toEqual([]);
	});

	it('takes the average over the months that count', () => {
		const [now, before, first] = [
			yearWith(2026, 100, [2, 3]),
			yearWith(2025, 60, [1, 6]),
			yearWith(2024, 90, [11, 12])
		];
		const years = all(now, before, first);
		// January to April, twelve months, and from November on.
		expect(perMonth(years, now, today)).toBe('50.00');
		expect(perMonth(years, before, today)).toBe('10.00');
		expect(perMonth(years, first, today)).toBe('90.00');
	});

	it('reads the months up to this one, in one or two parts', () => {
		const bars = monthBars(yearWith(2026, 100, [2, 3], 50), 'CHF', today, true, true);
		expect(bars).toHaveLength(12);
		expect(bars.filter(({ reading }) => reading !== null)).toHaveLength(4);
		expect(bars[2].parts).toEqual([100, 50]);
		expect(bars[2].reading?.day).toBe('März');
		expect(bars[2].reading?.value.replaceAll(',', '.')).toBe('Tanken 100.00 · Kosten 50.00 CHF');
		const phone = monthBars(yearWith(2025, 100, [2, 3]), 'CHF', today, false, false);
		expect(phone.map(({ name }) => name).join('')).toBe('JFMAMJJASOND');
		expect(phone.every(({ reading }) => reading !== null)).toBe(true);
		expect(phone[2].parts).toEqual([100]);
		expect(phone[2].reading?.spoken.replaceAll(',', '.')).toBe('März 2025: 100.00 CHF');
	});
});
