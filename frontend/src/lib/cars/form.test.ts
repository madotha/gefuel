import { describe, expect, it } from 'vitest';
import type { Car } from '#lib/api/client.ts';
import { checkCar, emptyCar, mergeCar, shownValue, valuesOf, type CarValues } from './form.ts';

const values = (overrides: Partial<CarValues> = {}): CarValues => ({
	...emptyCar('CHF'),
	name: 'Kombi',
	fuel_type: 'petrol',
	...overrides
});

describe('checkCar', () => {
	it('needs a name, a fuel type and a currency, nothing else', () => {
		expect(checkCar(emptyCar('')).errors).toEqual({
			name: 'required',
			fuel_type: 'required',
			currency: 'required'
		});
		expect(checkCar(values()).body).toEqual({
			name: 'Kombi',
			fuel_type: 'petrol',
			currency: 'CHF',
			tank_capacity_l: null,
			purchase_date: null,
			purchase_odometer_km: null
		});
	});

	it('sends numbers as decimal strings and the currency in capitals', () => {
		const typed = values({
			currency: ' eur ',
			tank_capacity_l: '55,5',
			purchase_odometer_km: '12’345'
		});
		expect(checkCar(typed).body).toMatchObject({
			currency: 'EUR',
			tank_capacity_l: '55.5',
			purchase_odometer_km: '12345'
		});
		expect(checkCar(values({ tank_capacity_l: 'voll' })).errors).toEqual({
			tank_capacity_l: 'invalid_number'
		});
	});
});

describe('mergeCar', () => {
	const base = values({ tank_capacity_l: '50' });

	it('keeps what was typed and names what differs', () => {
		const typed = { ...base, name: 'Familienauto' };
		const current = { ...base, name: 'Reisewagen', fuel_type: 'diesel' };
		expect(mergeCar(base, typed, current)).toEqual({
			values: { ...base, name: 'Familienauto', fuel_type: 'diesel' },
			kept: ['name'],
			taken: ['fuel_type']
		});
	});

	it('does not report the same change twice, or one only the user made', () => {
		const typed = { ...base, name: 'Reisewagen', tank_capacity_l: '50,0', currency: 'EUR' };
		const current = { ...base, name: 'Reisewagen' };
		expect(mergeCar(base, typed, current)).toEqual({ values: typed, kept: [], taken: [] });
	});

	it('an emptied field is a change too', () => {
		const typed = { ...base, tank_capacity_l: '' };
		const current = { ...base, tank_capacity_l: '60' };
		expect(mergeCar(base, typed, current)).toMatchObject({
			values: { tank_capacity_l: '' },
			kept: ['tank_capacity_l']
		});
	});
});

describe('a stored car', () => {
	const car: Car = {
		id: 'a',
		name: 'Kombi',
		fuel_type: 'petrol',
		currency: 'CHF',
		tank_capacity_l: '0.5',
		purchase_odometer_km: '0',
		role: 'owner',
		owner_display_name: 'Alex',
		plates: [],
		version: 1,
		created_at: '2026-12-21T00:00:00Z',
		updated_at: '2026-12-21T00:00:00Z'
	};

	it('shows a zero as a value and a missing one as none', () => {
		expect(shownValue(car, 'purchase_odometer_km')).toBe('0 km');
		expect(shownValue(car, 'purchase_date')).toBeNull();
		expect(valuesOf(car).purchase_odometer_km).toBe('0');
		expect(checkCar(valuesOf(car)).body?.tank_capacity_l).toBe('0.5');
	});
});
