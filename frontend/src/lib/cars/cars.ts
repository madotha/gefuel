import type { Car, FuelType } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import type { CarChoice } from '#lib/ui/CarSheet.svelte';

/**
 * The car the app shows: the account's default car. The server keeps it valid and picks the only car by itself, so
 * without one the user has no car, or several and has to choose. The app never guesses: a stop must not end up on
 * the wrong car.
 */
export function activeCar(cars: Car[] | null, defaultId: string | null | undefined): Car | null {
	return cars?.find((car) => car.id === defaultId) ?? null;
}

/** Whether the user may log stops for the car. Convenience only: the server decides. */
export const canLog = (car: Car | null): boolean => car !== null && car.role !== 'read_only';

const fuel: Record<FuelType, () => string> = {
	petrol: m.fuel_petrol,
	diesel: m.fuel_diesel,
	lpg: m.fuel_lpg,
	cng: m.fuel_cng,
	other: m.fuel_other
};
export const fuelTypes = Object.keys(fuel) as FuelType[];
export const fuelName = (type: FuelType): string => fuel[type]();

/** The role on a shared car; nothing on one's own. */
const roleName = (role: Car['role']): string | undefined =>
	role === 'member'
		? m.car_role_member()
		: role === 'read_only'
			? m.car_role_read_only()
			: undefined;

/** A car as the car sheet and the car list show it. */
export function carChoice(car: Car, defaultId: string | null | undefined): CarChoice {
	const parts = [
		fuel[car.fuel_type](),
		car.role === 'owner' ? m.car_own() : m.car_shared_by({ name: car.owner_display_name })
	];
	if (car.id === defaultId) parts.push(m.car_default());
	return {
		id: car.id,
		name: car.name,
		detail: parts.join(' · '),
		badge: roleName(car.role)
	};
}
