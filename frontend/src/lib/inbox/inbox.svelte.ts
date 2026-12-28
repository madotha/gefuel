import { api, failureOf, type Failure, type InboxEntry } from '#lib/api/client.ts';
import { countLeft, savedCount, saveCount, toSee } from './rules.ts';

/**
 * What the app said to the person: the number on the bell, and the entries while the inbox is open. The number is asked for at the start of the app
 * and whenever it comes back to the foreground; without a connection it is the last one known. An entry is read by being seen:
 * it keeps its dot while the inbox is open, and is marked when that is left.
 */
let user: string | null = null;
let unread = $state(0);
let entries = $state.raw<InboxEntry[] | null>(null);
/** What was new when it was opened, or came since: it stands on top until the inbox is left. */
let fresh = $state.raw<readonly string[]>([]);
let failure = $state.raw<Failure | null>(null);
/** How many places show the entries (a page, the sheet of the desktop). */
let open = 0;
let run = 0;

function set(count: number) {
	unread = count;
	if (user !== null) saveCount(user, count);
}

async function count(): Promise<void> {
	if (user === null) return;
	const mine = (run += 1);
	try {
		const answer = await api.inboxCount();
		if (mine === run) set(answer.unread);
	} catch {
		// The last number stays. Whoever is signed out learns it from everything else.
	}
}

async function load(): Promise<void> {
	const mine = (run += 1);
	try {
		const answer = await api.inbox();
		if (mine !== run) return;
		fresh = [...fresh, ...answer.entries.filter((entry) => entry.unread).map(({ id }) => id)];
		entries = answer.entries;
		failure = null;
		set(answer.unread);
	} catch (caught) {
		if (mine === run) failure = failureOf(caught);
	}
}

/** Marks what was shown, each entry in the version that was shown. */
async function see(): Promise<void> {
	const seen = toSee(entries ?? []);
	if (seen.length === 0) return;
	const mine = (run += 1);
	const marked = seen.map(({ id }) => id);
	entries = (entries ?? []).map((entry) =>
		marked.includes(entry.id) ? { ...entry, unread: false } : entry
	);
	set(countLeft(unread, seen.length));
	try {
		const answer = await api.inboxSeen(seen);
		if (mine === run) set(answer.unread);
	} catch {
		// Not marked: the number says so again, and next time they are new again.
		if (mine === run) await count();
	}
}

export const inbox = {
	get unread(): number {
		return unread;
	},
	get entries(): InboxEntry[] | null {
		return entries;
	},
	get failure(): Failure | null {
		return failure;
	},
	isFresh: (id: string): boolean => fresh.includes(id),
	/** Whose inbox it is; null: nobody is signed in, and nothing stays. */
	start(id: string | null): void {
		if (id === user) return;
		run += 1;
		user = id;
		entries = failure = null;
		fresh = [];
		unread = id === null ? 0 : savedCount(id);
		if (id === null) saveCount(null, 0);
		// The page may have been opened by its address or by a push message, and was there first.
		else void (open > 0 ? load() : count());
	},
	load,
	/** The entries are shown. Returns what is called when they are not any more. */
	show(): () => void {
		open += 1;
		if (open === 1) {
			fresh = [];
			failure = null;
		}
		// Not known yet whose: `start` loads then, and once is enough.
		if (user !== null) void load();
		return () => {
			open -= 1;
			if (open === 0) void see();
		};
	},
	/** The app comes back to the foreground, or goes. */
	visible(now: boolean): void {
		if (user === null) return;
		if (now) void (open > 0 ? load() : count());
		else if (open > 0) void see();
	},
	/** Something was done that can change what the entries say. */
	changed(): void {
		void (open > 0 ? load() : count());
	}
};
