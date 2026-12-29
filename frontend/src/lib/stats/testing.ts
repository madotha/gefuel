import type { StatBucket, StatPeriod, StatTotals } from '#lib/api/client.ts';

/** Made-up answers for the tests of the pages of statistics. */

export const today = '2026-12-28';

/** The last 12 months of a vehicle that is logged since 2023. */
export const period = (more: Partial<StatPeriod> = {}): StatPeriod => ({
	name: '12m',
	year: null,
	today,
	span: { from: '2025-12-28', to: today },
	compared: { from: '2024-12-28', to: '2025-12-27' },
	running: false,
	grain: 'months',
	stops: { from: '2023-02-01', to: '2026-12-20' },
	years: [2026, 2025],
	...more
});

export const totals = (more: Partial<StatTotals> = {}): StatTotals => ({
	stop_count: 14,
	volume_l: '512.4',
	paid_total: '884.60',
	paid_price_per_l: '1.726',
	unpaid_stop_count: 0,
	segment_count: 13,
	distance_km: '7800',
	l_per_100km: '6.57',
	cost_per_100km: '11.34',
	...more
});

export const bucket = (
	key: string,
	stops: number,
	paid: string,
	state: StatBucket['state'] = 'over'
): StatBucket => ({
	...totals({ stop_count: stops, paid_total: paid, volume_l: String(stops * 36) }),
	key,
	from: `${key}-01`.slice(0, 10),
	to: `${key}-28`.slice(0, 10),
	state
});
