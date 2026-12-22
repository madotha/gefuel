import type { FuelType, Vehicle, VehicleType } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import type { IconName } from '#lib/ui/icons.ts';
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

/** Whether the user may log stops for the vehicle. Convenience only: the server decides. */
export const canLog = (vehicle: Vehicle | null): boolean =>
	vehicle !== null && vehicle.role !== 'read_only';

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

const kinds: Record<VehicleType, { name: () => string; icon: IconName }> = {
	car: { name: m.vehicle_type_car, icon: 'car' },
	motorbike: { name: m.vehicle_type_motorbike, icon: 'motorbike' },
	moped: { name: m.vehicle_type_moped, icon: 'moped' },
	van: { name: m.vehicle_type_van, icon: 'van' },
	other: { name: m.vehicle_type_other, icon: 'vehicle' }
};
export const vehicleTypes = Object.keys(kinds) as VehicleType[];
export const vehicleTypeName = (type: VehicleType): string => kinds[type].name();
/** The icon of a vehicle's type; a neutral one for no vehicle (or a type this version does not know yet). */
export const vehicleIcon = (type: string | undefined): IconName =>
	kinds[type as VehicleType]?.icon ?? 'vehicle';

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
		icon: vehicleIcon(vehicle.vehicle_type),
		detail: parts.join(' · '),
		badge: roleName(vehicle.role)
	};
}
