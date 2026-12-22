import { describe, expect, it } from 'vitest';
import {
	checkStop,
	couponStart,
	emptyStop,
	isTouched,
	pinOf,
	preview,
	valuesOfStop,
	withOffset
} from './form.ts';
import { now, stop, summary, typed } from './samples.ts';

const context = { vehicleCurrency: 'CHF', now };
const errorsOf = (values: Parameters<typeof typed>[0]) => checkStop(typed(values), context).errors;

describe('checkStop', () => {
	it('needs litres, a price and the odometer, nothing else', () => {
		expect(checkStop(emptyStop('CHF', now), context).errors).toEqual({
			volume_l: 'required',
			pump_total: 'required',
			odometer_km: 'required'
		});
		expect(errorsOf({ odometer_km: '', odometer_unknown: true })).toBeNull();
	});

	it('sends what was typed as decimal strings, never a derived value', () => {
		expect(checkStop(typed(), context).body).toEqual({
			occurred_at: withOffset('2026-12-22T17:42'),
			odometer_km: '48543',
			is_full: true,
			missed_previous: false,
			volume_l: '42.2',
			price_entry: 'total',
			pump_total: '78.45',
			pump_price_per_l: null,
			coupon_per_l: null,
			paid_entry: 'calculated',
			paid_total: null,
			currency: 'CHF',
			fx_rate: null,
			fuel_type: null,
			fuel_type_other: null,
			station_name: null,
			station_lat: null,
			station_lon: null,
			tags: [],
			note: null
		});
	});

	it('reads three decimals as decimals, with comma and with point', () => {
		const values = typed({ volume_l: '42.200', price_entry: 'unit', pump_price_per_l: '1,859' });
		expect(checkStop(values, context).body).toMatchObject({
			volume_l: '42.200',
			price_entry: 'unit',
			pump_total: null,
			pump_price_per_l: '1.859'
		});
	});

	it('sends the picked station with its place, both or neither', () => {
		const picked = typed({
			station_name: 'Alpha Fuel',
			station_lat: '47.002',
			station_lon: '8.0005'
		});
		expect(checkStop(picked, context).body).toMatchObject({
			station_name: 'Alpha Fuel',
			station_lat: '47.002',
			station_lon: '8.0005'
		});
		// A place without its other half is no place.
		const half = checkStop(typed({ station_name: 'Alpha', station_lat: '47.002' }), context).body;
		expect([half?.station_lat, half?.station_lon]).toEqual([null, null]);
		expect(pinOf(typed({ station_lat: ' ', station_lon: '8' }))).toEqual({
			station_lat: null,
			station_lon: null
		});
	});

	it('sends the same request again for the same form, the way a retry needs it', () => {
		const picked = typed({
			station_name: 'Alpha Fuel',
			station_lat: '47.002',
			station_lon: '8.0005'
		});
		const first = checkStop(picked, { ...context, exactAt: '2026-12-22T17:42:30+01:00' });
		const again = checkStop(JSON.parse(JSON.stringify(picked)) as typeof picked, {
			...context,
			exactAt: '2026-12-22T17:42:30+01:00'
		});
		expect(again).toEqual(first);
	});

	it('sends the optional details, trimmed', () => {
		const values = typed({
			coupon: true,
			coupon_per_l: '0,05',
			paid_total: '76',
			currency: 'eur',
			fx_rate: '0.94123',
			odometer_unknown: true,
			missed_previous: true,
			fuel_type: 'other',
			fuel_type_other: ' E85 ',
			station_name: ' Hauptstrasse ',
			tags: 'Ferien, , Winter ',
			note: ' voll beladen '
		});
		expect(checkStop(values, context).body).toMatchObject({
			coupon_per_l: '0.05',
			paid_entry: 'typed',
			paid_total: '76',
			currency: 'EUR',
			fx_rate: '0.94123',
			odometer_km: null,
			missed_previous: true,
			fuel_type: 'other',
			fuel_type_other: 'E85',
			station_name: 'Hauptstrasse',
			tags: ['Ferien', 'Winter'],
			note: 'voll beladen'
		});
	});

	it('names a fuel only when it is another one', () => {
		const values = typed({ fuel_type: 'diesel', fuel_type_other: 'E85' });
		expect(checkStop(values, context).body).toMatchObject({
			fuel_type: 'diesel',
			fuel_type_other: null
		});
	});

	it('a rate counts only for another currency, and its absence is for the server to judge', () => {
		expect(checkStop(typed({ fx_rate: 'x' }), context).body?.fx_rate).toBeNull();
		expect(checkStop(typed({ currency: 'EUR' }), context).body?.fx_rate).toBeNull();
		expect(errorsOf({ currency: 'EUR', fx_rate: '0' })).toEqual({ fx_rate: 'not_positive' });
	});

	it('finds every wrong field at once, with the codes of the server', () => {
		expect(
			errorsOf({ volume_l: 'voll', pump_total: '78.456', odometer_km: '10000000', coupon: true })
		).toEqual({
			volume_l: 'invalid_number',
			pump_total: 'too_many_decimals',
			odometer_km: 'out_of_range',
			coupon_per_l: 'required'
		});
		expect(errorsOf({ coupon: true, coupon_per_l: '5' })).toEqual({
			coupon_per_l: 'coupon_too_large'
		});
		expect(errorsOf({ paid_total: '80' })).toEqual({ paid_total: 'paid_above_total' });
		expect(errorsOf({ occurred_at: '' })).toEqual({ occurred_at: 'required' });
		expect(errorsOf({ occurred_at: '2026-12-24T18:00' })).toEqual({ occurred_at: 'out_of_range' });
	});

	it('shows an error of the derived price at the price that was typed', () => {
		expect(errorsOf({ price_entry: 'unit', pump_price_per_l: '0.001', volume_l: '0.001' })).toEqual(
			{
				pump_price_per_l: 'not_positive'
			}
		);
	});

	it('repeats the instant as it was sent, unless the time was changed', () => {
		const exactAt = '2026-12-22T17:42:09-05:00';
		const at = (values = typed()) => checkStop(values, { ...context, exactAt }).body?.occurred_at;
		expect(at()).toBe(exactAt);
		expect(at(typed({ occurred_at: '2026-12-22T17:43' }))).toBe(withOffset('2026-12-22T17:43'));
	});
});

describe('preview', () => {
	it('calculates like the server: price per litre or total, and the amount paid', () => {
		expect(preview(typed({ volume_l: '42.2' }), 'CHF')).toEqual({
			pumpTotal: '78.45',
			pricePerL: '1.859',
			paid: '78.45',
			paidVehicle: null
		});
		const unit = typed({
			price_entry: 'unit',
			pump_price_per_l: '1.859',
			coupon: true,
			coupon_per_l: '0.05'
		});
		expect(preview(unit, 'CHF')).toMatchObject({ pumpTotal: '78.45', paid: '76.34' });
	});

	it('is empty until litres and price are there, and shows no amount paid while the coupon is wrong', () => {
		expect(preview(typed({ volume_l: '' }), 'CHF')).toBeNull();
		expect(preview(typed({ volume_l: '42.' }), 'CHF')?.pricePerL).toBe('1.868');
		expect(preview(typed({ coupon: true }), 'CHF')).toMatchObject({
			pricePerL: '1.859',
			paid: null
		});
	});

	it("converts with a typed rate, in the decimals of the vehicle's currency", () => {
		const values = typed({ currency: 'EUR', fx_rate: '0,94' });
		expect(preview(values, 'CHF')?.paidVehicle).toBe('73.74');
		expect(preview(values, 'JPY')?.paidVehicle).toBe('74');
		expect(preview({ ...values, currency: 'JPY', pump_total: '8000' }, 'CHF')?.paid).toBe('8000');
	});
});

describe('valuesOfStop', () => {
	it('gives back the body the stop was made from', () => {
		const stored = stop({
			coupon_per_l: '0.05',
			paid_entry: 'typed',
			paid_total: '72.00',
			fuel_type: 'lpg',
			tags: ['Ferien', 'Winter'],
			note: 'x'
		});
		const { body } = checkStop(valuesOfStop(stored), { ...context, exactAt: stored.occurred_at });
		expect(body).toMatchObject({
			occurred_at: stored.occurred_at,
			odometer_km: '48215',
			volume_l: '40.3',
			coupon_per_l: '0.05',
			paid_entry: 'typed',
			fuel_type: 'lpg',
			tags: ['Ferien', 'Winter']
		});
		expect(Number(body?.pump_total)).toBe(74.1);
		expect(valuesOfStop(stop({ odometer_km: null })).odometer_unknown).toBe(true);
	});

	it('carries the station and its place', () => {
		const at = valuesOfStop(stop({ station_name: 'Alpha', station_lat: '47.5', station_lon: '8' }));
		expect([at.station_lat, at.station_lon]).toEqual(['47.5', '8']);
		const without = valuesOfStop(stop({ station_name: 'Alpha' }));
		expect([without.station_lat, without.station_lon]).toEqual(['', '']);
	});
});

it('the form is touched by any change, and not by opening it', () => {
	const start = emptyStop('CHF', now);
	expect(isTouched({ ...start }, start)).toBe(false);
	expect(isTouched({ ...start, is_full: false }, start)).toBe(true);
	expect(isTouched({ ...start, station_lat: '1', station_lon: '2' }, start)).toBe(true);
});

it('a coupon starts with the last one in the same currency, else with 0.05', () => {
	const last = summary({ last_coupon_per_l: '0.07', last_coupon_currency: 'CHF' });
	expect(couponStart(last, 'CHF')).toMatch(/^0[.,]07$/);
	expect(couponStart(last, 'EUR')).toMatch(/^0[.,]05$/);
	expect(couponStart(null, 'CHF')).toMatch(/^0[.,]05$/);
});
