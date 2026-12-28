import type { Failure, FuelType, Plate, Vehicle, VehicleKind } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import type { IconName } from '#lib/ui/icons.ts';
import type { PlateSummary } from '#lib/ui/PlateBadge.svelte';
import type { SidebarVehicle } from '#lib/ui/Sidebar.svelte';
import type { VehicleChoice } from '#lib/ui/VehicleSheet.svelte';

/**
 * The vehicle the app shows: the account's default vehicle. The server keeps it valid and picks the only vehicle by itself, so
 * without one the user has no vehicle, or several and has to choose. The app never guesses: a stop must not end up on
 * the wrong vehicle.
 */
export function activeVehicle(
	vehicles: Vehicle[] | null,
	defaultId: string | null | undefined
): Vehicle | null {
	return vehicles?.find((vehicle) => vehicle.id === defaultId) ?? null;
}

type Filed = Pick<Vehicle, 'archived'>;
export const isArchived = (vehicle: Filed | null): boolean => vehicle?.archived != null;

/**
 * The vehicles in use. Whatever offers vehicles or counts them asks here, so that an archived one is nowhere but in the
 * archive. Null, as everywhere: not loaded.
 */
export function activeVehicles<T extends Filed>(vehicles: readonly T[]): T[];
export function activeVehicles<T extends Filed>(vehicles: readonly T[] | null): T[] | null;
export function activeVehicles<T extends Filed>(vehicles: readonly T[] | null): T[] | null {
	return vehicles?.filter((vehicle) => !isArchived(vehicle)) ?? null;
}

/** The archive, the newest first. */
export const archivedVehicles = (vehicles: readonly Vehicle[] | null): Vehicle[] =>
	(vehicles ?? [])
		.filter(isArchived)
		.toSorted((a, b) => (b.archived?.date ?? '').localeCompare(a.archived?.date ?? ''));

/** Whether the user may change what is on the vehicle. Convenience only: the server decides. */
export const canLog = (vehicle: Vehicle | null): boolean =>
	vehicle !== null && vehicle.role !== 'read_only' && !isArchived(vehicle);

/** No fuel stop, and one can only look: because of the archive, or of the role. */
export const noStopText = (vehicle: Vehicle): string =>
	(isArchived(vehicle) ? m.home_first_stop_archived : m.home_first_stop_read_only)({
		vehicle: vehicle.name
	});

/**
 * The vehicles a stop that was refused can go to. Also its own when that is archived by now: one that was made before still
 * arrives there, so correcting it can be all it needs. Not when the archive is the reason: then nothing typed helps.
 */
export const vehiclesFor = (
	vehicles: readonly Vehicle[],
	{ vehicle: own, failure }: { vehicle: string; failure: Failure | null }
): Vehicle[] => {
	const late = failure?.kind === 'problem' && failure.code === 'vehicle_archived';
	return vehicles.filter(
		(vehicle) =>
			canLog(vehicle) ||
			(!late && vehicle.id === own && isArchived(vehicle) && vehicle.role !== 'read_only')
	);
};

const fuel: Record<FuelType, () => string> = {
	petrol: m.fuel_petrol,
	diesel: m.fuel_diesel,
	lpg: m.fuel_lpg,
	cng: m.fuel_cng,
	other: m.fuel_other
};
export const fuelTypes = Object.keys(fuel) as FuelType[];
/** The fuel for the screen: its own name if someone typed one. */
export const fuelName = (type: FuelType, other?: string | null): string =>
	type === 'other' && other ? other : fuel[type]();

/** In the order of the picker; "other" and no vehicle share the neutral icon. */
const kinds: Record<VehicleKind, { name: () => string; icon: IconName }> = {
	car: { name: m.vehicle_kind_car, icon: 'car' },
	compact: { name: m.vehicle_kind_compact, icon: 'compact' },
	sedan: { name: m.vehicle_kind_sedan, icon: 'sedan' },
	estate: { name: m.vehicle_kind_estate, icon: 'estate' },
	suv: { name: m.vehicle_kind_suv, icon: 'suv' },
	convertible: { name: m.vehicle_kind_convertible, icon: 'convertible' },
	minivan: { name: m.vehicle_kind_minivan, icon: 'minivan' },
	pickup: { name: m.vehicle_kind_pickup, icon: 'pickup' },
	van: { name: m.vehicle_kind_van, icon: 'van' },
	camper: { name: m.vehicle_kind_camper, icon: 'camper' },
	truck: { name: m.vehicle_kind_truck, icon: 'truck' },
	tractor: { name: m.vehicle_kind_tractor, icon: 'tractor' },
	motorbike: { name: m.vehicle_kind_motorbike, icon: 'motorbike' },
	moped: { name: m.vehicle_kind_moped, icon: 'moped' },
	other: { name: m.vehicle_kind_other, icon: 'vehicle' }
};
export const vehicleKinds = Object.keys(kinds) as VehicleKind[];
/** A kind this version does not know yet (a newer server) is "other", never an error. */
export const vehicleKindName = (kind: string): string =>
	(kinds[kind as VehicleKind] ?? kinds.other).name();
/** The icon of a vehicle's kind; a neutral one for no vehicle (or a kind this version does not know yet). */
export const vehicleIcon = (kind: string | undefined): IconName =>
	kinds[kind as VehicleKind]?.icon ?? 'vehicle';

/** The first plate and how many more there are; nothing without a plate. */
export function plateSummary(plates: Pick<Plate, 'plate'>[]): PlateSummary | undefined {
	if (plates.length === 0) return undefined;
	const plate = plates[0].plate;
	const more = plates.length - 1;
	const label =
		more === 0
			? m.vehicle_plate_spoken({ plate })
			: more === 1
				? m.vehicle_plate_spoken_one_more({ plate })
				: m.vehicle_plate_spoken_more({ plate, count: String(more) });
	return { plate, more, label };
}

/** The role on a shared vehicle; nothing on one's own. */
const roleName = (role: Vehicle['role']): string | undefined =>
	role === 'member'
		? m.vehicle_role_member()
		: role === 'read_only'
			? m.vehicle_role_read_only()
			: undefined;

/** A vehicle as the vehicle sheet and the vehicle list show it. */
export function vehicleChoice(
	vehicle: Vehicle,
	defaultId: string | null | undefined
): VehicleChoice {
	const parts = [
		fuelName(vehicle.fuel_type, vehicle.fuel_type_other),
		vehicle.role === 'owner'
			? m.vehicle_own()
			: m.vehicle_shared_by({ name: vehicle.owner_display_name })
	];
	if (vehicle.id === defaultId) parts.push(m.vehicle_default());
	return {
		id: vehicle.id,
		name: vehicle.name,
		icon: vehicleIcon(vehicle.vehicle_kind),
		detail: parts.join(' · '),
		plate: plateSummary(vehicle.plates),
		badge: roleName(vehicle.role)
	};
}

/** A vehicle in the sidebar, where there is room for two short lines: the role counts more than "default". */
export function sidebarVehicle(
	vehicle: Vehicle,
	defaultId: string | null | undefined
): SidebarVehicle {
	const second =
		roleName(vehicle.role) ?? (vehicle.id === defaultId ? m.vehicle_default() : m.vehicle_own());
	return {
		id: vehicle.id,
		name: vehicle.name,
		icon: vehicleIcon(vehicle.vehicle_kind),
		detail: `${fuelName(vehicle.fuel_type, vehicle.fuel_type_other)} · ${second}`,
		plate: plateSummary(vehicle.plates)
	};
}

/** A vehicle in the wide list: the type stands in the line, "default" or the role in a pill. */
export function vehicleRow(vehicle: Vehicle, defaultId: string | null | undefined) {
	const choice = vehicleChoice(vehicle, null);
	return {
		...choice,
		detail: `${vehicleKindName(vehicle.vehicle_kind)} · ${choice.detail}`,
		isDefault: vehicle.id === defaultId,
		readOnly: vehicle.role === 'read_only'
	};
}
