import type { Failure, Vehicle } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { isArchived } from './vehicles.ts';

type Seen = Pick<Vehicle, 'id' | 'name' | 'role' | 'archived'>;

/** Refused because the vehicle can only be looked at by now: the page has to be drawn anew without what changes something. */
export const onlyReads = (failure: Failure): boolean =>
	failure.kind === 'problem' && ['forbidden', 'vehicle_archived'].includes(failure.code);

/**
 * What changed about the user's access between two loads: a vehicle is gone, in the archive or back from it, or the role is another
 * one.
 */
export function accessChanges(
	before: readonly Seen[],
	after: readonly Seen[]
): { id: string; text: string }[] {
	return before.flatMap((was) => {
		const { id, name, role } = was;
		const now = after.find((vehicle) => vehicle.id === id);
		if (now === undefined) return [{ id, text: m.access_gone({ name }) }];
		if (isArchived(now) !== isArchived(was)) {
			const told = isArchived(now) ? m.access_archived : m.access_reactivated;
			return [{ id, text: told({ name: now.name }) }];
		}
		if (now.role === role) return [];
		const text = {
			owner: m.access_owner,
			member: m.access_member,
			read_only: m.access_read_only
		}[now.role]({ name: now.name });
		return [{ id, text }];
	});
}

/** Vehicles whose access the user is changing right now (deleting, leaving, handing over, archiving): no news to them. */
const own = new Set<string>();

export const ownChange = {
	/** Runs `action`, which takes the vehicle away from the user, or changes their role or the archive. */
	async during<T>(id: string, action: () => Promise<T>): Promise<T> {
		own.add(id);
		try {
			return await action();
		} catch (error) {
			own.delete(id);
			throw error;
		}
	},
	/** Whether the user did it themselves; asked once per change. */
	take: (id: string): boolean => own.delete(id)
};
