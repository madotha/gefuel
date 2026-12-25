import type {
	CreateVehicle,
	FuelType,
	UpdateVehicle,
	Vehicle,
	VehicleKind
} from '#lib/api/client.ts';
import { decimalText, editableNumber, formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { fuelName, fuelTypes, vehicleKindName } from './vehicles.ts';

/** The fields of a vehicle as typed. */
export interface VehicleValues {
	name: string;
	vehicle_kind: string;
	fuel_type: string;
	/** The name of another fuel. Kept while a different fuel is chosen, and sent only with `other`. */
	fuel_type_other: string;
	currency: string;
	tank_capacity_l: string;
	purchase_date: string;
	purchase_odometer_km: string;
	/** The tank was full then. It counts only with the reading. */
	purchase_full_tank: boolean;
}
/** What the page shows and compares. The name of another fuel is part of the fuel. */
export type VehicleField = Exclude<keyof VehicleValues, 'fuel_type_other'>;

export const vehicleFields: readonly VehicleField[] = [
	'name',
	'vehicle_kind',
	'fuel_type',
	'currency',
	'tank_capacity_l',
	'purchase_date',
	'purchase_odometer_km',
	'purchase_full_tank'
];

const numbers: readonly VehicleField[] = ['tank_capacity_l', 'purchase_odometer_km'];

export const emptyVehicle = (currency: string): VehicleValues => ({
	name: '',
	vehicle_kind: 'car',
	fuel_type: '',
	fuel_type_other: '',
	currency,
	tank_capacity_l: '',
	purchase_date: '',
	purchase_odometer_km: '',
	purchase_full_tank: false
});

export const valuesOf = (vehicle: Vehicle): VehicleValues => ({
	name: vehicle.name,
	vehicle_kind: vehicle.vehicle_kind,
	fuel_type: vehicle.fuel_type,
	fuel_type_other: vehicle.fuel_type_other ?? '',
	currency: vehicle.currency,
	tank_capacity_l: vehicle.tank_capacity_l ? editableNumber(vehicle.tank_capacity_l) : '',
	purchase_date: vehicle.purchase_date ?? '',
	purchase_odometer_km: vehicle.purchase_odometer_km
		? editableNumber(vehicle.purchase_odometer_km)
		: '',
	// An older server does not know it.
	purchase_full_tank: vehicle.purchase_full_tank ?? false
});

/** A field as the server would store it, so "50" and "50,0" are the same. */
function canonical(field: VehicleField, values: VehicleValues): string {
	if (field === 'purchase_full_tank') return String(values.purchase_full_tank);
	const text = values[field].trim();
	if (field === 'fuel_type') return `${text} ${otherFuel(values) ?? ''}`;
	if (field === 'currency') return text.toUpperCase();
	if (!numbers.includes(field)) return text;
	const number = decimalText(text);
	if (number === null) return text;
	return number.includes('.') ? number.replace(/\.?0+$/, '') : number;
}

/** The typed name of another fuel; none while a different fuel is chosen. */
const otherFuel = (values: VehicleValues): string | null =>
	(values.fuel_type === 'other' && values.fuel_type_other.trim()) || null;

const same = (field: VehicleField, a: VehicleValues, b: VehicleValues) =>
	canonical(field, a) === canonical(field, b);

type Checked =
	| { body: Omit<UpdateVehicle, 'version'> & CreateVehicle; errors: null }
	| { body: null; errors: Record<string, string> };

/** The body for the API, or the fields that cannot be sent. The server checks the rest. */
export function checkVehicle(values: VehicleValues): Checked {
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
			vehicle_kind: values.vehicle_kind as VehicleKind,
			fuel_type: values.fuel_type as FuelType,
			fuel_type_other: otherFuel(values),
			currency: canonical('currency', values),
			tank_capacity_l: tank,
			purchase_date: values.purchase_date || null,
			purchase_odometer_km: odometer,
			purchase_full_tank: values.purchase_full_tank
		},
		errors: null
	};
}

export interface Merged {
	/** For the form: what the user typed, and the current value where they changed nothing. */
	values: VehicleValues;
	/** Changed by both, differently: the form keeps what the user typed. */
	kept: VehicleField[];
	/** Changed elsewhere only: the form shows the current value now. */
	taken: VehicleField[];
}

/**
 * After a version conflict: `base` is what the form started with, `typed` what is in it, `current` the vehicle as it is
 * now. Nothing typed is dropped, and nothing changed elsewhere is overwritten without being named.
 */
export function mergeVehicle(
	base: VehicleValues,
	typed: VehicleValues,
	current: VehicleValues
): Merged {
	const merged: Merged = { values: { ...typed }, kept: [], taken: [] };
	for (const field of vehicleFields) {
		if (same(field, typed, current)) continue;
		if (same(field, typed, base)) {
			Object.assign(merged.values, { [field]: current[field] });
			if (field === 'fuel_type') merged.values.fuel_type_other = current.fuel_type_other;
			merged.taken.push(field);
		} else if (!same(field, base, current)) {
			merged.kept.push(field);
		}
	}
	return merged;
}

export const fieldLabel: Record<VehicleField, () => string> = {
	name: m.vehicle_name,
	vehicle_kind: m.vehicle_type,
	fuel_type: m.vehicle_fuel_type,
	currency: m.vehicle_currency,
	tank_capacity_l: m.vehicle_tank_size,
	purchase_date: m.vehicle_purchase_date,
	purchase_odometer_km: m.vehicle_purchase_odometer,
	purchase_full_tank: m.vehicle_purchase_full
};

/** A field of a stored vehicle for the screen; null when it is empty. */
export function shownValue(vehicle: Vehicle, field: VehicleField): string | null {
	switch (field) {
		case 'vehicle_kind':
			return vehicleKindName(vehicle.vehicle_kind);
		case 'fuel_type':
			return fuelName(vehicle.fuel_type, vehicle.fuel_type_other);
		case 'tank_capacity_l':
			return vehicle.tank_capacity_l ? `${formatNumber(vehicle.tank_capacity_l)} l` : null;
		case 'purchase_date':
			return vehicle.purchase_date ? formatDate(vehicle.purchase_date) : null;
		case 'purchase_odometer_km':
			return vehicle.purchase_odometer_km
				? `${formatNumber(vehicle.purchase_odometer_km)} km`
				: null;
		case 'purchase_full_tank':
			return vehicle.purchase_full_tank ? m.value_yes() : null;
		default:
			return vehicle[field];
	}
}
