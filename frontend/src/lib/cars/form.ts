import type { Car, CreateCar, FuelType, UpdateCar } from '#lib/api/client.ts';
import { decimalText, editableNumber, formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { fuelName, fuelTypes } from './cars.ts';

/** The fields of a car as typed. */
export interface CarValues {
	name: string;
	fuel_type: string;
	currency: string;
	tank_capacity_l: string;
	purchase_date: string;
	purchase_odometer_km: string;
}
export type CarField = keyof CarValues;

export const carFields: readonly CarField[] = [
	'name',
	'fuel_type',
	'currency',
	'tank_capacity_l',
	'purchase_date',
	'purchase_odometer_km'
];

const numbers: readonly CarField[] = ['tank_capacity_l', 'purchase_odometer_km'];

export const emptyCar = (currency: string): CarValues => ({
	name: '',
	fuel_type: '',
	currency,
	tank_capacity_l: '',
	purchase_date: '',
	purchase_odometer_km: ''
});

export const valuesOf = (car: Car): CarValues => ({
	name: car.name,
	fuel_type: car.fuel_type,
	currency: car.currency,
	tank_capacity_l: car.tank_capacity_l ? editableNumber(car.tank_capacity_l) : '',
	purchase_date: car.purchase_date ?? '',
	purchase_odometer_km: car.purchase_odometer_km ? editableNumber(car.purchase_odometer_km) : ''
});

/** A field as the server would store it, so "50" and "50,0" are the same. */
function canonical(field: CarField, typed: string): string {
	const text = typed.trim();
	if (field === 'currency') return text.toUpperCase();
	if (!numbers.includes(field)) return text;
	const number = decimalText(text);
	if (number === null) return text;
	return number.includes('.') ? number.replace(/\.?0+$/, '') : number;
}

const same = (field: CarField, a: string, b: string) => canonical(field, a) === canonical(field, b);

type Checked =
	| { body: Omit<UpdateCar, 'version'> & CreateCar; errors: null }
	| { body: null; errors: Record<string, string> };

/** The body for the API, or the fields that cannot be sent. The server checks the rest. */
export function checkCar(values: CarValues): Checked {
	const errors: Record<string, string> = {};
	if (values.name.trim() === '') errors.name = 'required';
	if (!(fuelTypes as readonly string[]).includes(values.fuel_type)) errors.fuel_type = 'required';
	if (values.currency.trim() === '') errors.currency = 'required';
	const number = (field: 'tank_capacity_l' | 'purchase_odometer_km') => {
		if (values[field].trim() === '') return null;
		const text = decimalText(values[field]);
		if (text === null) errors[field] = 'invalid_number';
		return text;
	};
	const tank = number('tank_capacity_l');
	const odometer = number('purchase_odometer_km');
	if (Object.keys(errors).length > 0) return { body: null, errors };
	return {
		body: {
			name: values.name.trim(),
			fuel_type: values.fuel_type as FuelType,
			currency: canonical('currency', values.currency),
			tank_capacity_l: tank,
			purchase_date: values.purchase_date || null,
			purchase_odometer_km: odometer
		},
		errors: null
	};
}

export interface Merged {
	/** For the form: what the user typed, and the current value where they changed nothing. */
	values: CarValues;
	/** Changed by both, differently: the form keeps what the user typed. */
	kept: CarField[];
	/** Changed elsewhere only: the form shows the current value now. */
	taken: CarField[];
}

/**
 * After a version conflict: `base` is what the form started with, `typed` what is in it, `current` the car as it is
 * now. Nothing typed is dropped, and nothing changed elsewhere is overwritten without being named.
 */
export function mergeCar(base: CarValues, typed: CarValues, current: CarValues): Merged {
	const merged: Merged = { values: { ...typed }, kept: [], taken: [] };
	for (const field of carFields) {
		if (same(field, typed[field], current[field])) continue;
		if (same(field, typed[field], base[field])) {
			merged.values[field] = current[field];
			merged.taken.push(field);
		} else if (!same(field, base[field], current[field])) {
			merged.kept.push(field);
		}
	}
	return merged;
}

export const fieldLabel: Record<CarField, () => string> = {
	name: m.car_name,
	fuel_type: m.car_fuel_type,
	currency: m.car_currency,
	tank_capacity_l: m.car_tank_size,
	purchase_date: m.car_purchase_date,
	purchase_odometer_km: m.car_purchase_odometer
};

/** A field of a stored car for the screen; null when it is empty. */
export function shownValue(car: Car, field: CarField): string | null {
	switch (field) {
		case 'fuel_type':
			return fuelName(car.fuel_type);
		case 'tank_capacity_l':
			return car.tank_capacity_l ? `${formatNumber(car.tank_capacity_l)} l` : null;
		case 'purchase_date':
			return car.purchase_date ? formatDate(car.purchase_date) : null;
		case 'purchase_odometer_km':
			return car.purchase_odometer_km ? `${formatNumber(car.purchase_odometer_km)} km` : null;
		default:
			return car[field];
	}
}
