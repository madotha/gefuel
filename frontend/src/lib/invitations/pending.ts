import { TabValue } from '#lib/session-store.ts';

export const parsePending = (value: unknown): string | null =>
	typeof value === 'string' && value !== '' ? value : null;

/**
 * The token of a link to a vehicle while its reader signs in (password, code, or at the identity provider, which loads the
 * page again). Kept only from the tap on "sign in" on, in this browser tab, for 30 minutes at most; the invitation page
 * takes it out as soon as it opens again. Never in an address, so it reaches no log, history entry or referrer.
 */
export const pendingInvitation = new TabValue('gefuel.invitation', 30, parsePending);
