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
		expect(shown.consumption).toEqual({
			value: '6.8',
			unit: 'L/100\u00a0km',
			note: m.home_period_year()
		});
		expect(shown.cost).toMatchObject({ value: '12.58', unit: 'CHF' });
		expect(shown.since).toEqual({ value: '9', unit: m.home_days() });
		expect(shown.recent).toEqual({ value: '1,189.06', unit: 'CHF' });
		expect(shown.prices?.values).toEqual([1.799, 1.839]);
		// For the larger chart of the desktop, and the lines below its tiles.
		expect(shown.prices?.points).toEqual([
			{ value: 1.799, day: '30 Nov' },
			{ value: 1.839, day: '13 Dec' }
		]);
		expect(shown.prices?.latest).toBe('1.839');
		expect(shown.prices?.readings[0]).toEqual({
			day: '30 Nov',
			value: '1.799 CHF/L',
			spoken: m.home_price_on({ price: '1.799 CHF/L', date: '30 Nov' })
		});
		expect(shown.wide).toEqual({
			since: m.home_since_note({ date: '13 Dec' }),
			recent: m.history_month_count({ count: '2' })
		});
		expect(shown.prices?.description).toContain('1.799');
		expect(shown.prices?.description).toContain('1.839');
		expect(view({}, 'de-DE').recent.value).toBe('1.189,06');
	});

	it('names the month of the first stop when there are less than 12 months', () => {
		const averages = { ...summary().averages, from: '2026-09-03', full_period: false };
		expect(view({ averages }).consumption.note).toBe(
			m.home_period_since({ month: 'September 2026' })
		);
	});

	it('shows a dash and what is missing, never a number, without a measured stretch', () => {
		const averages = { ...summary().averages, l_per_100km: null, cost_per_100km: null };
		const shown = view({
			averages,
			last_stop: stop({ is_full: false, consumption: { state: 'none' } })
		});
		for (const tile of [shown.consumption, shown.cost]) {
			expect(tile).toEqual({
				value: '–',
				spoken: m.home_no_value(),
				note: m.home_needs_two_full()
			});
		}
		expect(shown.last.stats[0].label).toBe(m.home_partial_fill());
		expect(shown.last.stats[2]).toMatchObject({ value: '–', spoken: m.home_no_value() });
	});

	it('keeps the stop’s currency in the card and the vehicle’s in the tiles', () => {
		const shown = view({ last_stop: stop({ currency: 'EUR' }) });
		expect(shown.last.currency).toBe('EUR');
		expect(shown.last.stats[1].unit).toBe('EUR/L');
		expect(shown.cost.unit).toBe('CHF');
		expect(shown.recent.unit).toBe('CHF');
	});

	it('has no line below two prices', () => {
		expect(view({ recent_prices: summary().recent_prices.slice(1) }).prices).toBeNull();
	});

	it('shows no decimals in a currency without any', () => {
		const shown = view({ currency: 'JPY', last_30_days: { paid_total: '5224', stop_count: 1 } });
		expect(shown.recent.value).toBe('5,224');
		expect(shown.cost.value).toBe('13');
	});

	it('says today and one day', () => {
		const since = (local_date: string) => view({ last_stop: stop({ local_date }) }).since;
		expect(since('2026-12-22')).toEqual({ value: m.home_today() });
		expect(since('2026-12-21')).toEqual({ value: '1', unit: m.home_day() });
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
