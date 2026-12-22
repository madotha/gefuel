import type { MemberInfo, MemberRole, Vehicle } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/** Someone with access to a vehicle, as the list shows them. */
export interface Person {
	/** null for the owner of someone else's vehicle: the server names them, but not their ID. */
	id: string | null;
	name: string;
	role: Vehicle['role'];
	you: boolean;
}

/** Everyone with access: the owner first, then the members in the server's order (by name). */
export function peopleOf(
	vehicle: Pick<Vehicle, 'role' | 'owner_display_name'>,
	me: { id: string },
	members: readonly MemberInfo[]
): Person[] {
	const own = vehicle.role === 'owner';
	return [
		{ id: own ? me.id : null, name: vehicle.owner_display_name, role: 'owner', you: own },
		...members.map((member) => ({
			id: member.user_id,
			name: member.display_name,
			role: member.role,
			you: member.user_id === me.id
		}))
	];
}

/** The first letters of the first and the last word, for the circle next to a name. */
export function initials(name: string): string {
	const words = name.split(/\s+/).filter(Boolean);
	const parts = words.length > 1 ? [words[0], words[words.length - 1]] : words;
	// By character, not by code unit: a name may start with an emoji.
	return parts.map((word) => [...word][0].toLocaleUpperCase()).join('');
}

export function roleName(role: Vehicle['role']): string {
	if (role === 'owner') return m.sharing_role_owner();
	return role === 'member' ? m.vehicle_role_member() : m.vehicle_role_read_only();
}

/** What a role may do, in one line. */
export const roleHint = (role: MemberRole): string =>
	role === 'member' ? m.sharing_role_member_hint() : m.sharing_role_read_only_hint();
