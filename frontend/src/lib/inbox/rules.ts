import type { InboxEntry, StopVersion } from '#lib/api/client.ts';

/** The rules of the bell and the inbox that need no server. */

/** The most entries the server marks at once; it never lists more. */
const MOST = 200;

/** What is marked as read when the inbox is left: the new ones, in the version that was shown. */
export const toSee = (entries: readonly InboxEntry[]): StopVersion[] =>
	entries
		.filter(({ unread }) => unread)
		.slice(0, MOST)
		.map(({ id, version }) => ({ id, version }));

export const countLeft = (unread: number, seen: number): number => Math.max(0, unread - seen);

/** The number on the bell; empty: none. */
export const bellText = (unread: number): string =>
	unread <= 0 ? '' : unread > 99 ? '99+' : String(unread);

// ---- The last number, for a start without a connection ----

const KEY = 'gefuel.inbox-count';

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
function device(): Store | null {
	try {
		return localStorage;
	} catch {
		return null;
	}
}

/** Only that of the same person. */
export function savedCount(user: string, store: Store | null = device()): number {
	try {
		const saved = JSON.parse(store?.getItem(KEY) ?? 'null') as {
			user?: unknown;
			unread?: unknown;
		} | null;
		return saved?.user === user && typeof saved.unread === 'number' ? saved.unread : 0;
	} catch {
		return 0;
	}
}

/** Null: signed out, it goes. */
export function saveCount(
	user: string | null,
	unread: number,
	store: Store | null = device()
): void {
	try {
		if (user === null) store?.removeItem(KEY);
		else store?.setItem(KEY, JSON.stringify({ user, unread }));
	} catch {
		// Then the bell has no number until the server is asked.
	}
}
