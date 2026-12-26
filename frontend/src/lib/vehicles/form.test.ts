import { describe, expect, it } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import {
	checkVehicle,
	emptyVehicle,
	mergeVehicle,
	shownValue,
	valuesOf,
	type VehicleValues
} from './form.ts';

const values = (overrides: Partial<VehicleValues> = {}): VehicleValues => ({
	...emptyVehicle('CHF'),
	name: 'Kombi',
	fuel_type: 'petrol',
	...overrides
});

describe('checkVehicle', () => {
	it('needs a name, a fuel type and a currency, nothing else', () => {
		expect(checkVehicle(emptyVehicle('')).errors).toEqual({
			name: 'required',
			fuel_type: 'required',
			currency: 'required'
		});
		expect(checkVehicle(values()).body).toEqual({
			name: 'Kombi',
			vehicle_kind: 'car',
			fuel_type: 'petrol',
			fuel_type_other: null,
			currency: 'CHF',
			tank_capacity_l: null,
			purchase_date: null,
			purchase_odometer_km: null,
			purchase_full_tank: false
		});
	});

	it('sends the name of another fuel only with that choice', () => {
		const typed = values({ fuel_type: 'other', fuel_type_other: ' E85 ' });
		expect(checkVehicle(typed).body).toMatchObject({ fuel_type: 'other', fuel_type_other: 'E85' });
		expect(checkVehicle({ ...typed, fuel_type_other: ' ' }).body?.fuel_type_other).toBeNull();
		// The form keeps the text, so choosing "other" again brings it back.
		expect(checkVehicle({ ...typed, fuel_type: 'diesel' }).body).toMatchObject({
			fuel_type: 'diesel',
			fuel_type_other: null
		});
	});

	it('sends numbers as decimal strings and the currency in capitals', () => {
		const typed = values({
			currency: ' eur ',
			tank_capacity_l: '55,5',
			purchase_odometer_km: '12’345',
			purchase_full_tank: true
		});
		expect(checkVehicle(typed).body).toMatchObject({
			currency: 'EUR',
			tank_capacity_l: '55.5',
			purchase_odometer_km: '12345',
			purchase_full_tank: true
		});
		expect(checkVehicle(values({ tank_capacity_l: 'voll' })).errors).toEqual({
			tank_capacity_l: 'invalid_number'
		});
	});
});

describe('mergeVehicle', () => {
	const base = values({ tank_capacity_l: '50' });

	it('keeps what was typed and names what differs', () => {
		const typed = { ...base, name: 'Familienauto' };
		const current = { ...base, name: 'Reisewagen', fuel_type: 'diesel' };
		expect(mergeVehicle(base, typed, current)).toEqual({
			values: { ...base, name: 'Familienauto', fuel_type: 'diesel' },
			kept: ['name'],
			taken: ['fuel_type']
		});
	});

	it('does not report the same change twice, or one only the user made', () => {
		const typed = { ...base, name: 'Reisewagen', tank_capacity_l: '50,0', currency: 'EUR' };
		const current = { ...base, name: 'Reisewagen' };
		expect(mergeVehicle(base, typed, current)).toEqual({ values: typed, kept: [], taken: [] });
	});

	it('takes a fuel and its typed name together', () => {
		const e85 = { ...base, fuel_type: 'other', fuel_type_other: 'E85' };
		const e10 = { ...e85, fuel_type_other: 'E10' };
		const diesel = { ...base, fuel_type: 'diesel' };
		// Changed elsewhere only.
		expect(mergeVehicle(e85, e85, e10)).toEqual({ values: e10, kept: [], taken: ['fuel_type'] });
		expect(mergeVehicle(e85, e85, diesel)).toEqual({
			values: diesel,
			kept: [],
			taken: ['fuel_type']
		});
		// Changed by both.
		const mine = { ...e85, fuel_type_other: 'HVO100' };
		expect(mergeVehicle(e85, mine, e10)).toEqual({ values: mine, kept: ['fuel_type'], taken: [] });
		// A text left over from before another fuel was chosen is no difference.
		const leftover = { ...diesel, fuel_type_other: 'E85' };
		expect(mergeVehicle(e85, leftover, diesel)).toEqual({ values: leftover, kept: [], taken: [] });
	});

	it('the vehicle type is merged like the rest', () => {
		const current = { ...base, vehicle_kind: 'van' };
		expect(mergeVehicle(base, base, current)).toEqual({
			values: current,
			kept: [],
			taken: ['vehicle_kind']
		});
	});

	it('an emptied field is a change too', () => {
		const typed = { ...base, tank_capacity_l: '' };
		const current = { ...base, tank_capacity_l: '60' };
		expect(mergeVehicle(base, typed, current)).toMatchObject({
			values: { tank_capacity_l: '' },
			kept: ['tank_capacity_l']
		});
	});
});

describe('a stored vehicle', () => {
	const vehicle: Vehicle = {
		id: 'a',
		name: 'Kombi',
		vehicle_kind: 'motorbike',
		vehicle_type: 'motorbike',
		fuel_type: 'petrol',
		currency: 'CHF',
		tank_capacity_l: '0.5',
		purchase_odometer_km: '0',
		purchase_full_tank: false,
		role: 'owner',
		owner_display_name: 'Alex',
		has_costs: false,
		reminders: true,
		plates: [],
		version: 1,
		created_at: '2026-12-21T00:00:00Z',
		updated_at: '2026-12-21T00:00:00Z'
	};

	it('shows its type, and another fuel by its typed name', () => {
		expect(shownValue(vehicle, 'vehicle_kind')).toBe('Motorrad');
		const other = { ...vehicle, fuel_type: 'other', fuel_type_other: 'E85' } as const;
		expect(shownValue(other, 'fuel_type')).toBe('E85');
		expect(valuesOf(other).fuel_type_other).toBe('E85');
		expect(shownValue({ ...other, fuel_type_other: null }, 'fuel_type')).toBe('Anderer Treibstoff');
	});

	it('shows a zero as a value and a missing one as none', () => {
		expect(shownValue(vehicle, 'purchase_odometer_km')).toBe('0 km');
		expect(shownValue(vehicle, 'purchase_date')).toBeNull();
		expect(valuesOf(vehicle).purchase_odometer_km).toBe('0');
		expect(checkVehicle(valuesOf(vehicle)).body?.tank_capacity_l).toBe('0.5');
	});
});
