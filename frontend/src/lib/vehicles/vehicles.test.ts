import { describe, expect, it } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import { activeVehicle, canLog, vehicleChoice, vehicleIcon, vehicleTypes } from './vehicles.ts';

const vehicle = (overrides: Partial<Vehicle> = {}): Vehicle => ({
	id: 'a',
	name: 'Kombi',
	vehicle_type: 'car',
	fuel_type: 'petrol',
	currency: 'CHF',
	role: 'owner',
	owner_display_name: 'Alex',
	plates: [],
	version: 1,
	created_at: '2026-12-21T00:00:00Z',
	updated_at: '2026-12-21T00:00:00Z',
	...overrides
});

describe('activeVehicle', () => {
	const vehicles = [vehicle(), vehicle({ id: 'b' })];

	it('is the default vehicle', () => {
		expect(activeVehicle(vehicles, 'b')?.id).toBe('b');
	});

	it('is none without a default, never a guess', () => {
		expect(activeVehicle(vehicles, null)).toBeNull();
		expect(activeVehicle(vehicles, 'gone')).toBeNull();
		expect(activeVehicle([], null)).toBeNull();
		expect(activeVehicle(null, 'a')).toBeNull();
	});
});

describe('canLog', () => {
	it('needs a vehicle and more than reading rights', () => {
		expect(canLog(null)).toBe(false);
		expect(canLog(vehicle())).toBe(true);
		expect(canLog(vehicle({ role: 'member' }))).toBe(true);
		expect(canLog(vehicle({ role: 'read_only' }))).toBe(false);
	});
});

describe('vehicleChoice', () => {
	it('names the role only on shared vehicles', () => {
		expect(vehicleChoice(vehicle(), 'a').badge).toBeUndefined();
		expect(vehicleChoice(vehicle({ role: 'member' }), null).badge).toBeTruthy();
		expect(vehicleChoice(vehicle({ role: 'member' }), null).detail).toContain('Alex');
	});

	it('shows the type as an icon and another fuel by its typed name', () => {
		expect(vehicleChoice(vehicle({ vehicle_type: 'motorbike' }), null).icon).toBe('motorbike');
		const other = vehicle({ fuel_type: 'other', fuel_type_other: 'E85' });
		expect(vehicleChoice(other, null).detail).toMatch(/^E85 · /);
	});

	it('says which vehicle is the default', () => {
		const parts = (defaultId: string) =>
			vehicleChoice(vehicle(), defaultId).detail.split(' · ').length;
		expect(parts('a')).toBe(parts('b') + 1);
	});
});

describe('vehicleIcon', () => {
	it('tells every type apart, and is neutral without a vehicle', () => {
		expect(new Set(vehicleTypes.map(vehicleIcon)).size).toBe(vehicleTypes.length);
		expect(vehicleIcon(undefined)).toBe('vehicle');
		expect(vehicleIcon('tractor')).toBe('vehicle');
	});
});
