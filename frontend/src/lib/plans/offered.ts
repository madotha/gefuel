import type { Me, Vehicle } from '#lib/api/client.ts';
import { costsOffered } from '#lib/costs/offered.ts';
import { canLog } from '#lib/vehicles/vehicles.ts';

/**
 * Whether the app offers a new date or contract. As for costs: an admin switches it off for the instance (the server then takes no new
 * ones), each person for themselves. What is there is shown either way.
 */
export const mayAdd = (me: Me | null | undefined, vehicle: Vehicle | null): boolean =>
	costsOffered(me) && canLog(vehicle);
