import { describe, expect, it } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import {
	activeVehicle,
	activeVehicles,
	archivedVehicles,
	canLog,
	plateSummary,
	sidebarVehicle,
	vehicleChoice,
	vehicleIcon,
	vehicleKindName,
	vehicleKinds,
	vehicleRow,
	vehiclesFor
} from './vehicles.ts';

const vehicle = (overrides: Partial<Vehicle> = {}): Vehicle => ({
	id: 'a',
	name: 'Kombi',
	vehicle_kind: 'car',
	vehicle_type: 'car',
	fuel_type: 'petrol',
	currency: 'CHF',
	purchase_full_tank: false,
	role: 'owner',
	owner_display_name: 'Alex',
	has_costs: false,
	reminders: true,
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

describe('the archive', () => {
	const archived = (id: string, date: string, over: Partial<Vehicle> = {}) =>
		vehicle({ id, archived: { reason: 'sold', date }, ...over });
	const all = [vehicle(), archived('old', '2020-05-01'), archived('new', '2026-05-01')];

	it('is no vehicle in use, and nobody changes anything in it', () => {
		expect(activeVehicles(all).map(({ id }) => id)).toEqual(['a']);
		expect(activeVehicles(null)).toBeNull();
		expect(archivedVehicles(all).map(({ id }) => id)).toEqual(['new', 'old']);
		expect(all.map(canLog)).toEqual([true, false, false]);
	});

	it('takes only its own refused stop, and not when the archive is the reason', () => {
		const refused = (own: string, code: string) => ({
			vehicle: own,
			failure: { kind: 'problem', status: 409, code, requestId: null } as const
		});
		const ids = (own: string, code = 'odometer_out_of_order') =>
			vehiclesFor(all, refused(own, code)).map(({ id }) => id);
		expect(ids('a')).toEqual(['a']);
		expect(ids('old')).toEqual(['a', 'old']);
		expect(ids('old', 'vehicle_archived')).toEqual(['a']);
		const reader = archived('x', '2026-05-01', { role: 'read_only' });
		expect(vehiclesFor([reader], { vehicle: 'x', failure: null })).toEqual([]);
	});
});

describe('vehicleChoice', () => {
	it('names the role only on shared vehicles', () => {
		expect(vehicleChoice(vehicle(), 'a').badge).toBeUndefined();
		expect(vehicleChoice(vehicle({ role: 'member' }), null).badge).toBeTruthy();
		expect(vehicleChoice(vehicle({ role: 'member' }), null).detail).toContain('Alex');
	});

	it('shows the kind as an icon and another fuel by its typed name', () => {
		expect(vehicleChoice(vehicle({ vehicle_kind: 'motorbike' }), null).icon).toBe('motorbike');
		const other = vehicle({ fuel_type: 'other', fuel_type_other: 'E85' });
		expect(vehicleChoice(other, null).detail).toMatch(/^E85 · /);
	});

	it('says which vehicle is the default', () => {
		const parts = (defaultId: string) =>
			vehicleChoice(vehicle(), defaultId).detail.split(' · ').length;
		expect(parts('a')).toBe(parts('b') + 1);
	});
});

describe('sidebarVehicle', () => {
	it('names the role of a shared vehicle, also of the default, else "default" or "your vehicle"', () => {
		const second = (role: Vehicle['role'], defaultId: string | null) =>
			sidebarVehicle(vehicle({ role }), defaultId).detail;
		expect(second('owner', 'a')).toBe('Benzin · Standard');
		expect(second('owner', 'b')).toBe('Benzin · dein Fahrzeug');
		expect(second('member', 'a')).toBe('Benzin · Mitglied');
		expect(second('read_only', null)).toBe('Benzin · Nur lesen');
	});
});

describe('vehicleRow', () => {
	it('has the type in its line, and "default" apart from it', () => {
		const row = vehicleRow(vehicle(), 'a');
		expect(row.detail).toBe('Auto · Benzin · dein Fahrzeug');
		expect(row).toMatchObject({ isDefault: true, readOnly: false });
		expect(vehicleRow(vehicle({ role: 'read_only' }), 'b')).toMatchObject({
			isDefault: false,
			readOnly: true
		});
	});
});

describe('the kinds of vehicles', () => {
	it('are 15, a car first, each with its own icon and name', () => {
		expect(vehicleKinds).toHaveLength(15);
		expect(vehicleKinds[0]).toBe('car');
		expect(new Set(vehicleKinds.map(vehicleIcon)).size).toBe(15);
		expect(new Set(vehicleKinds.map(vehicleKindName)).size).toBe(15);
	});

	it('are neutral without a vehicle, and for a kind of a newer server', () => {
		expect(vehicleIcon(undefined)).toBe('vehicle');
		expect(vehicleIcon('spaceship')).toBe('vehicle');
		expect(vehicleKindName('spaceship')).toBe(vehicleKindName('other'));
	});
});

describe('plateSummary', () => {
	const plates = (count: number) =>
		Array.from({ length: count }, (_, index) => ({ plate: `ZH ${index + 1}` }));

	it('is the first plate and the number of the others, said in one sentence', () => {
		expect(plateSummary([])).toBeUndefined();
		expect(plateSummary(plates(1))).toEqual({ plate: 'ZH 1', more: 0, label: 'Kennzeichen ZH 1' });
		expect(plateSummary(plates(2))?.label).toBe('Kennzeichen ZH 1, 1 weiteres');
		expect(plateSummary(plates(3))).toEqual({
			plate: 'ZH 1',
			more: 2,
			label: 'Kennzeichen ZH 1, 2 weitere'
		});
	});
});
