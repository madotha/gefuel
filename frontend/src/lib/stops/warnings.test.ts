import { describe, expect, it } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { warningText } from './answers.ts';
import { checkStop } from './form.ts';
import { now, stop, summary, typed, vehicle } from './samples.ts';
import { odometerHint, saysMissing, stopWarnings } from './warnings.ts';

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

	it('a missing stop explains a long way, up to 5000 km', () => {
		const marked = { missed_previous: true };
		expect(kinds({ odometer_km: '53215', ...marked })).toEqual([]);
		expect(kinds({ odometer_km: '53216', ...marked })).toEqual(['jump']);
	});

	it('a long way and too little consumption say the same as "is a stop missing?", too much does not', () => {
		const same = (more: Parameters<typeof typed>[0]) =>
			stopWarnings(typed(more), vehicle(), summary()).map(saysMissing);
		// 42.2 L on 2985 km, and on 100 km
		expect(same({ odometer_km: '51200' })).toEqual([true, true]);
		expect(same({ odometer_km: '48315' })).toEqual([false]);
	});

	it('a consumption outside 2 to 30 L/100 km, or far above the average once there is one', () => {
		expect(kinds({ odometer_km: '48315' })).toEqual(['consumption']);
		expect(kinds({ odometer_km: '48815', volume_l: '11.9', paid: '21.88' })).toEqual([
			'consumption'
		]);
		// 12.79 L/100 km
		expect(kinds({ odometer_km: '48545' }, vehicle(), average(2))).toEqual([]);
		expect(kinds({ odometer_km: '48545' }, vehicle(), average(3))).toEqual(['consumption']);
	});

	it('clearly more paid than the effective price; some cents are the rounding of the till', () => {
		const at = (more: Parameters<typeof typed>[0]) =>
			stopWarnings(typed(more), vehicle(), null).map(warningText);
		setLocale('de', { reload: false });
		expect(at({ paid: '27.05', effective: '27.03' })).toEqual([]);
		expect(at({ paid: '79.44', effective: '78.45' })).toEqual([]);
		expect(at({ paid: '70', effective: '78.45' })).toEqual([]);
		const text =
			/^Du hast deutlich mehr bezahlt als den effektiven Preis: 79[.,]45 statt 78[.,]45 CHF\. Stimmt das\?$/;
		expect(at({ paid: '79.45', effective: '78.45' })[0]).toMatch(text);
		// 42.2 L x 1.859 = 78.45
		const unit = { price_entry: 'unit', pump_price_per_l: '1.859' } as const;
		expect(at({ ...unit, paid_total: '79.45' })[0]).toMatch(text);
		// Compared after the discount: 78.45 - 2.11 = 76.34.
		const coupon = { coupon: true, coupon_per_l: '0.05' };
		expect(at({ ...unit, ...coupon, paid_total: '78.45' })).toHaveLength(1);
		// It stops nothing.
		const values = typed({ paid: '79.45', effective: '78.45' });
		expect(checkStop(values, { vehicleCurrency: 'CHF', now }).errors).toBeNull();
	});

	it('does not ask again about the amount paid of a stored stop, unless an amount was changed', () => {
		const start = typed({ paid: '80', effective: '78.45' });
		const again = (more: Parameters<typeof typed>[0]) =>
			stopWarnings(typed({ paid: '80', effective: '78.45', ...more }), vehicle(), null, start)
				.length > 0;
		expect(again({ note: 'card fee', odometer_km: '48600', paid: '80,00' })).toBe(false);
		for (const change of [
			{ volume_l: '42' },
			{ effective: '78.50' },
			{ price_entry: 'unit', pump_price_per_l: '1.859', paid_total: '80' },
			{ coupon: true, coupon_per_l: '0.01' },
			{ currency: 'EUR' },
			{ paid: '81' }
		] as const) {
			expect(again(change), JSON.stringify(change)).toBe(true);
		}
	});

	it('mopeds and motorbikes may use as little as 1 L/100 km', () => {
		const values = { odometer_km: '48815', volume_l: '7', paid: '12.87' };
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
		const before = { occurred_at: '2026-12-01T10:00', odometer_km: '1', paid: '300' };
		expect(kinds(before)).toEqual([]);
		expect(odometerHint(typed(before), summary())).toBeNull();
	});
});
