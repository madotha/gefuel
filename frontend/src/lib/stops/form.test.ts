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
const bodyOf = (values: Parameters<typeof typed>[0]) => checkStop(typed(values), context).body;

describe('checkStop', () => {
	it('needs litres, a price and the odometer, nothing else', () => {
		expect(checkStop(emptyStop('CHF', now), context).errors).toEqual({
			volume_l: 'required',
			paid: 'required',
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
		expect(checkStop(picked, context).body).not.toHaveProperty('station_osm_id');
		const onMap = { ...picked, station_osm_id: 'node/1' };
		expect(checkStop(onMap, context).body?.station_osm_id).toBe('node/1');
		// The API takes it only with a name.
		const unnamed = checkStop({ ...onMap, station_name: ' ' }, context).body;
		expect(unnamed).not.toHaveProperty('station_osm_id');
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
			effective: '76.34',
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
			paid_total: '78.45',
			pump_total: '78.45',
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

	it('sends a trip meter only when one is entered, with one decimal', () => {
		const read = (trip_a_km: string) => checkStop(typed({ trip_a_km }), context);
		expect(read('661,6').body).toMatchObject({ trip_a_km: '661.6' });
		expect(read('0').body).toMatchObject({ trip_a_km: '0' });
		expect(read(' ').body).not.toHaveProperty('trip_a_km');
		expect(read('661.65').errors).toEqual({ trip_a_km: 'too_many_decimals' });
		expect(read('1000000').errors).toEqual({ trip_a_km: 'out_of_range' });
		expect(read('x').errors).toEqual({ trip_a_km: 'invalid_number' });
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
			errorsOf({ volume_l: 'voll', paid: '78.456', odometer_km: '10000000', coupon: true })
		).toEqual({
			volume_l: 'invalid_number',
			paid: 'too_many_decimals',
			odometer_km: 'out_of_range',
			coupon_per_l: 'required'
		});
		const unit = { price_entry: 'unit', pump_price_per_l: '1.8', coupon: true } as const;
		expect(errorsOf({ ...unit, coupon_per_l: '5' })).toEqual({ coupon_per_l: 'coupon_too_large' });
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

describe('the amounts of the receipt', () => {
	const read = (values: Parameters<typeof typed>[0]) => {
		const { body } = checkStop(typed(values), context);
		return body && [body.pump_total, body.paid_entry, body.paid_total];
	};
	const discount = { volume_l: '40.3', coupon: true, coupon_per_l: '0.05' };

	it('the price paid is after the discount: the total before it is calculated', () => {
		expect(read({ paid: '27.05' })).toEqual(['27.05', 'calculated', null]);
		// 40.3 x 0.05 = 2.015: half a cent, and the amount paid stays exactly the typed one.
		expect(read({ ...discount, paid: '68' })).toEqual(['70.01', 'calculated', null]);
		expect(preview(typed({ ...discount, paid: '68' }), 'CHF')?.paid).toBe('68.00');
	});

	it('with the effective price the difference is kept', () => {
		expect(read({ paid: '27.05', effective: '27.03' })).toEqual(['27.03', 'typed', '27.05']);
		expect(read({ ...discount, paid: '68.05', effective: '68.03' })).toEqual([
			'70.04',
			'typed',
			'68.05'
		]);
	});

	it('with a price per litre the amount paid may be typed', () => {
		const unit = { price_entry: 'unit', pump_price_per_l: '1.859' } as const;
		// What was typed for the other way of entering does not count.
		expect(read({ ...unit, effective: '1' })).toEqual([null, 'calculated', null]);
		expect(read({ ...unit, paid_total: '78.40' })).toEqual([null, 'typed', '78.40']);
	});

	it('are checked as typed, not only as a sum with the discount', () => {
		const wrong = (values: Parameters<typeof typed>[0]) => errorsOf({ ...discount, ...values });
		expect(wrong({ paid: '-1' })).not.toEqual({});
		expect(wrong({ paid: '68.001' })).toEqual({ paid: 'too_many_decimals' });
		expect(wrong({ paid: '68', effective: '0' })).toEqual({ effective: 'not_positive' });
		expect(wrong({ paid: '', effective: '68' })).toEqual({ paid: 'required' });
	});

	it('are nothing for free fuel, whatever the discount says; 0 beside a price is a voucher', () => {
		const free = {
			pump_total: '0',
			coupon_per_l: null,
			paid_entry: 'calculated',
			paid_total: null
		};
		for (const values of [
			{ paid: '0' },
			{ paid: '0,00', effective: '0' },
			{ paid: '0', effective: '' }
		])
			expect(bodyOf({ ...discount, ...values }), JSON.stringify(values)).toMatchObject(free);
		expect(bodyOf({ ...discount, price_entry: 'unit', pump_price_per_l: '0' })).toMatchObject({
			pump_price_per_l: '0',
			coupon_per_l: null,
			paid_total: null
		});
		expect(preview(typed({ ...discount, paid: '0' }), 'CHF')).toMatchObject({
			paid: '0.00',
			pricePerL: '0.000'
		});
		expect(errorsOf({ price_entry: 'unit', pump_price_per_l: '0', paid_total: '5' })).toEqual({
			paid_total: 'not_allowed'
		});
		expect(bodyOf({ paid: '0', effective: '68' })).toMatchObject({
			pump_total: '68',
			paid_entry: 'typed',
			paid_total: '0'
		});
	});

	it('come back from a stored stop, and saved without a change they are the same', () => {
		for (const coupon_per_l of [null, '0.05']) {
			// 74.10 and 74.11 give the same amount after 2.015 of discount: the stored one stays.
			for (const pump_total of ['74.10', '74.11']) {
				for (const paid of [null, '72.00', '80.00']) {
					const stored = stop({
						volume_l: '40.3',
						pump_total,
						coupon_per_l,
						paid_entry: paid ? 'typed' : 'calculated',
						...(paid && { paid_total: paid })
					});
					const { body } = checkStop(valuesOfStop(stored), context);
					const what = JSON.stringify([coupon_per_l, pump_total, paid]);
					expect(Number(body?.pump_total), what).toBe(Number(pump_total));
					expect(body?.paid_entry, what).toBe(stored.paid_entry);
					expect(body?.paid_total && Number(body.paid_total), what).toBe(paid && Number(paid));
				}
			}
		}
	});

	it('are shown after the discount', () => {
		const shown = (more: Parameters<typeof stop>[0]) => {
			const { paid, effective, paid_total } = valuesOfStop(stop(more));
			return [paid, effective, paid_total].map((text) => text && Number(text.replace(',', '.')));
		};
		expect(shown({ coupon_per_l: '0.05' })).toEqual([72.09, '', '']);
		const typedPaid = { paid_entry: 'typed', paid_total: '72.10' } as const;
		expect(shown({ coupon_per_l: '0.05', ...typedPaid })).toEqual([72.1, 72.09, '']);
		expect(shown({ price_entry: 'unit', ...typedPaid })).toEqual(['', '', 72.1]);
		expect(shown({ price_entry: 'unit' })).toEqual(['', '', '']);
	});
});

describe('preview', () => {
	it('calculates like the server: price per litre or total, and the amount paid', () => {
		expect(preview(typed({ volume_l: '42.2' }), 'CHF')).toEqual({
			pumpTotal: '78.45',
			pricePerL: '1.859',
			effective: '78.45',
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
		const unit = typed({ price_entry: 'unit', pump_price_per_l: '1.859', coupon: true });
		expect(preview(unit, 'CHF')).toMatchObject({ pumpTotal: '78.45', paid: null });
		// The price per litre is the one before the discount: not known without it.
		expect(preview(typed({ coupon: true }), 'CHF')).toBeNull();
	});

	it("converts with a typed rate, in the decimals of the vehicle's currency", () => {
		const values = typed({ currency: 'EUR', fx_rate: '0,94' });
		expect(preview(values, 'CHF')?.paidVehicle).toBe('73.74');
		expect(preview(values, 'JPY')?.paidVehicle).toBe('74');
		expect(preview({ ...values, currency: 'JPY', paid: '8000' }, 'CHF')?.paid).toBe('8000');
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
