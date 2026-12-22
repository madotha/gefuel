import { describe, expect, it } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import { stop, summary, typed, vehicle } from './samples.ts';
import { odometerHint, stopWarnings } from './warnings.ts';

const kinds = (
	values: Parameters<typeof typed>[0] = {},
	of: Vehicle = vehicle(),
	known = summary()
) => stopWarnings(typed(values), of, known).map((warning) => warning.kind);

const average = (segments: number) =>
	summary({
		averages: { ...summary().averages, segment_count: segments, l_per_100km: '6.80' }
	});

describe('stopWarnings', () => {
	it('is silent for a usual stop, and without anything to compare with', () => {
		// 42.2 L on 600 km
		expect(kinds({ odometer_km: '48815' })).toEqual([]);
		expect(stopWarnings(typed(), vehicle(), null)).toEqual([]);
	});

	it('more litres than the tank holds, only when its size is known', () => {
		const usual = { odometer_km: '48815' };
		expect(kinds(usual, vehicle({ tank_capacity_l: '42.2' }))).toEqual([]);
		expect(kinds(usual, vehicle({ tank_capacity_l: '42' }))).toEqual(['tank']);
	});

	it('a price more than 25 % away from the last one in the same currency', () => {
		const at = (price: string, more = {}) =>
			kinds({ odometer_km: '48815', price_entry: 'unit', pump_price_per_l: price, ...more });
		expect(at('2.298')).toEqual([]);
		expect(at('2.299')).toEqual(['price']);
		expect(at('1.380')).toEqual([]);
		expect(at('1.379')).toEqual(['price']);
		expect(at('9', { currency: 'EUR' })).toEqual([]);
	});

	it('no distance, or more than 1500 km', () => {
		expect(kinds({ odometer_km: '48215' })).toEqual(['same']);
		expect(kinds({ odometer_km: '49715' })).toEqual([]);
		expect(kinds({ odometer_km: '49716' })).toEqual(['jump']);
	});

	it('a consumption outside 2 to 30 L/100 km, or far above the average once there is one', () => {
		expect(kinds({ odometer_km: '48315' })).toEqual(['consumption']);
		expect(kinds({ odometer_km: '48815', volume_l: '11.9', pump_total: '21.88' })).toEqual([
			'consumption'
		]);
		// 12.79 L/100 km
		expect(kinds({ odometer_km: '48545' }, vehicle(), average(2))).toEqual([]);
		expect(kinds({ odometer_km: '48545' }, vehicle(), average(3))).toEqual(['consumption']);
	});

	it('mopeds and motorbikes may use as little as 1 L/100 km', () => {
		const values = { odometer_km: '48815', volume_l: '7', pump_total: '12.87' };
		const moped = vehicle({ vehicle_kind: 'moped' });
		expect(kinds(values)).toEqual(['consumption']);
		expect(kinds(values, moped)).toEqual([]);
	});

	it('no consumption after a partial fill, for one, or across a missing stop', () => {
		const far = { odometer_km: '48315' };
		expect(kinds({ ...far, is_full: false })).toEqual([]);
		expect(kinds({ ...far, missed_previous: true })).toEqual([]);
		const partial = summary({ last_stop: stop({ is_full: false }) });
		expect(kinds(far, vehicle(), partial)).toEqual([]);
	});

	it('compares nothing with a later stop', () => {
		const before = { occurred_at: '2026-12-01T10:00', odometer_km: '1', pump_total: '300' };
		expect(kinds(before)).toEqual([]);
		expect(odometerHint(typed(before), summary())).toBeNull();
	});
});
