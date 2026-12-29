import { describe, expect, it } from 'vitest';
import type { VehicleSummary } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { dashboardView, daysBetween, localDate, shortDate } from './view.ts';

type Stop = NonNullable<VehicleSummary['last_stop']>;

const stop = (changes: Partial<Stop> = {}) =>
	({
		id: 's6',
		local_date: '2026-12-13',
		is_full: true,
		volume_l: '38.75',
		pump_price_per_l: '1.889',
		pump_total: '80.00',
		paid_price_per_l: '1.839',
		paid_total: '71.26',
		currency: 'CHF',
		consumption: { state: 'known', l_per_100km: '6.55' },
		...changes
	}) as Stop;

const summary = (changes: Partial<VehicleSummary> = {}): VehicleSummary => ({
	currency: 'CHF',
	stop_count: 6,
	last_stop: stop(),
	averages: {
		from: '2025-12-22',
		to: '2026-12-22',
		full_period: true,
		distance_km: '1000',
		segment_count: 5,
		l_per_100km: '6.80',
		cost_per_100km: '12.58'
	},
	last_30_days: { paid_total: '1189.06', stop_count: 2 },
	recent_prices: [
		{ stop_id: 's5', local_date: '2026-11-30', price_per_l: '1.799', currency: 'CHF' },
		{ stop_id: 's6', local_date: '2026-12-13', price_per_l: '1.839', currency: 'CHF' }
	],
	...changes
});

const view = (changes: Partial<VehicleSummary> = {}, locale = 'en-GB') => {
	const shown = dashboardView(summary(changes), locale);
	if (!shown) throw new Error('no view');
	return shown;
};

describe('dashboardView', () => {
	it('is none without a stop', () => {
		expect(dashboardView(summary({ stop_count: 0, last_stop: null }), 'en-GB')).toBeNull();
	});

	it('shows the numbers of the server in the browser’s format', () => {
		const shown = view();
		expect(shown.last).toMatchObject({ id: 's6', amount: '71.26', currency: 'CHF' });
		expect(shown.last.stats.map((s) => [s.value, s.unit])).toEqual([
			['38.75', 'L'],
			['1.839', 'CHF/L'],
			['6.6', 'L/100\u00a0km']
		]);
	});

	it('keeps the stop’s currency in the card', () => {
		const shown = view({ last_stop: stop({ currency: 'EUR' }) });
		expect(shown.last.currency).toBe('EUR');
		expect(shown.last.stats[1].unit).toBe('EUR/L');
	});

	it('shows a dash and what is missing in the card, never a number, without a measured stretch', () => {
		const shown = view({ last_stop: stop({ is_full: false, consumption: { state: 'none' } }) });
		expect(shown.last.stats[0].label).toBe(m.home_partial_fill());
		expect(shown.last.stats[2]).toMatchObject({ value: '–', spoken: m.home_no_value() });
	});
});

describe('dates', () => {
	it('takes the date of the device', () => {
		expect(localDate(new Date(2026, 0, 5, 23, 59))).toBe('2026-01-05');
	});

	it('counts days across the change of the clocks, and none for tomorrow', () => {
		expect(daysBetween('2026-03-28', '2026-03-30')).toBe(2);
		expect(daysBetween('2026-12-23', '2026-12-22')).toBe(0);
	});

	it('names the year only when it is another one', () => {
		expect(shortDate('2026-12-13', '2026-12-22', 'en-GB')).toBe('13 Dec');
		expect(shortDate('2025-12-13', '2026-12-22', 'en-GB')).toBe('13 Dec 2025');
	});
});
