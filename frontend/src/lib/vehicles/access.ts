import type { Vehicle } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

type Seen = Pick<Vehicle, 'id' | 'name' | 'role'>;

/** What changed about the user's access between two loads: a vehicle is gone, or the role is another one. */
export function accessChanges(
	before: readonly Seen[],
	after: readonly Seen[]
): { id: string; text: string }[] {
	return before.flatMap(({ id, name, role }) => {
		const now = after.find((vehicle) => vehicle.id === id);
		if (now === undefined) return [{ id, text: m.access_gone({ name }) }];
		if (now.role === role) return [];
		const text = {
			owner: m.access_owner,
			member: m.access_member,
			read_only: m.access_read_only
		}[now.role]({ name: now.name });
		return [{ id, text }];
	});
}

/** Vehicles whose access the user is changing right now (deleting, leaving, handing over): no news to them. */
const own = new Set<string>();

export const ownChange = {
	/** Runs `action`, which takes the vehicle away from the user or changes their role. */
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
