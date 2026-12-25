import type { FuelStop, Vehicle, VehicleSummary } from '#lib/api/client.ts';
import { emptyStop, type StopValues } from './form.ts';

// Only for the unit tests of this folder.

export const now = new Date(2026, 11, 22, 17, 42, 30);

export const typed = (overrides: Partial<StopValues> = {}): StopValues => ({
	...emptyStop('CHF', now),
	volume_l: '42,2',
	paid: '78.45',
	odometer_km: "48'543",
	...overrides
});

export const stop = (overrides: Partial<FuelStop> = {}): FuelStop => ({
	id: '0193e7a0-0000-7000-8000-000000000001',
	occurred_at: '2026-12-12T08:10:25+01:00',
	local_date: '2026-12-12',
	odometer_km: '48215',
	trip_a_km: null,
	trip_b_km: null,
	is_full: true,
	missed_previous: false,
	volume_l: '40.3',
	price_entry: 'total',
	pump_total: '74.10',
	pump_price_per_l: '1.839',
	coupon_per_l: null,
	paid_entry: 'calculated',
	paid_total: '74.10',
	paid_price_per_l: '1.839',
	currency: 'CHF',
	fx_rate: '1',
	fx_source: 'same',
	fx_rate_date: null,
	paid_total_vehicle: '74.10',
	fuel_type: null,
	fuel_type_other: null,
	station_name: null,
	station_lat: null,
	station_lon: null,
	station_osm_id: null,
	tags: [],
	note: null,
	consumption: { state: 'none', l_per_100km: null },
	version: 1,
	created_at: '2026-12-12T07:11:00Z',
	updated_at: '2026-12-12T07:11:00Z',
	...overrides
});

export const summary = (overrides: Partial<VehicleSummary> = {}): VehicleSummary => ({
	currency: 'CHF',
	stop_count: 1,
	last_stop: stop(),
	last_odometer: {
		odometer_km: '48215',
		occurred_at: '2026-12-12T08:10:25+01:00',
		stop_id: stop().id
	},
	last_coupon_per_l: null,
	last_coupon_currency: null,
	averages: {
		from: null,
		to: '2026-12-22',
		full_period: false,
		distance_km: '0',
		segment_count: 0,
		l_per_100km: null,
		cost_per_100km: null
	},
	last_30_days: { paid_total: '74.10', stop_count: 1 },
	recent_prices: [],
	...overrides
});

export const vehicle = (overrides: Partial<Vehicle> = {}): Vehicle =>
	({
		currency: 'CHF',
		fuel_type: 'petrol',
		vehicle_kind: 'car',
		tank_capacity_l: null,
		...overrides
	}) as Vehicle;
