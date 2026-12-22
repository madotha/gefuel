import type { MemberRole } from '#lib/api/client.ts';
import { TabValue } from '#lib/session-store.ts';

/** What was chosen when a step-up went to the identity provider, which loads the page again. IDs only, never a link. */
export type ResumeAction =
	| { view: 'add'; person: string; search: string; role: MemberRole }
	| { view: 'link'; role: MemberRole }
	| { view: 'transfer'; person: string }
	| { view: 'switch'; setting: SharingSetting; on: boolean };

export type SharingSetting = 'share_from_list' | 'share_by_link';

export interface Resume {
	/** The account it belongs to. */
	user: string;
	/** The vehicle's page; null: the administration. */
	vehicle: string | null;
	action: ResumeAction;
}

const isRole = (value: unknown): value is MemberRole => value === 'member' || value === 'read_only';
const isText = (value: unknown): value is string => typeof value === 'string';

function parseAction(value: Record<string, unknown>): ResumeAction | null {
	const { view, person, search, role, setting, on } = value;
	if (view === 'add' && isText(person) && isText(search) && isRole(role)) {
		return { view, person, search, role };
	}
	if (view === 'link' && isRole(role)) return { view, role };
	if (view === 'transfer' && isText(person)) return { view, person };
	if (view !== 'switch' || typeof on !== 'boolean') return null;
	if (setting !== 'share_from_list' && setting !== 'share_by_link') return null;
	return { view, setting, on };
}

export function parseResume(value: unknown): Resume | null {
	if (typeof value !== 'object' || value === null) return null;
	const { user, vehicle, action } = value as Record<string, unknown>;
	if (!isText(user) || !(vehicle === null || isText(vehicle))) return null;
	if (typeof action !== 'object' || action === null) return null;
	const known = parseAction(action as Record<string, unknown>);
	if (known === null || (known.view === 'switch') !== (vehicle === null)) return null;
	return { user, vehicle, action: known };
}

/** Kept as long as a step-up counts. */
export const resume = new TabValue('gefuel.resume', 10, parseResume);

/**
 * The provider sends the browser back to a few fixed pages only; a step-up on a vehicle's page returns to the settings.
 * The ID of the vehicle whose page goes on from there, if any.
 */
export function resumeTarget(url: URL, user: string, kept: Resume | null): string | null {
	const back =
		url.searchParams.get('oidc') === 'reauthenticated' || url.searchParams.has('oidc_error');
	if (url.pathname !== '/settings' || !back) return null;
	return kept !== null && kept.user === user ? kept.vehicle : null;
}
