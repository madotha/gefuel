import { openDB, type DBSchema, type IDBPDatabase, type IDBPTransaction } from 'idb';
import type { CreateFuelStop, Failure, FuelStop } from '#lib/api/client.ts';

/**
 * What the app keeps in IndexedDB: the stops that wait to be sent (`outbox`), what the screens need without a
 * connection (`cache`), and who is sending where there are no Web Locks (`lease`).
 *
 * The outbox is the only copy of what someone typed. Its rules:
 *   - an entry goes only when the server has confirmed the stop, or when its owner discards it;
 *   - every access names the account, and another account's entry is as if it were not there;
 *   - an update of the database (`UPGRADES`) may drop the cache, never the outbox;
 *   - every function throws when it cannot store: nobody may say "saved" then.
 */

export const DB_NAME = 'gefuel';

/** A stop that waits. Stored as it is, so later versions of the app have to understand it: only add optional fields. */
export interface OutboxEntry {
	/** The stop's UUIDv7, also in `body`. */
	id: string;
	/** The account it belongs to; it is sent only for that one. */
	user: string;
	vehicle: string;
	/** For the screen, when the vehicle is no longer there. */
	vehicle_name: string;
	vehicle_currency: string;
	/** The request, the same for every attempt. */
	body: CreateFuelStop & { id: string };
	/** When it was put here (ISO). */
	saved_at: string;
	/** `waiting`: is sent by itself; `refused`: the user has to correct or discard it. */
	state: 'waiting' | 'refused';
	/** Why the server refused it: codes, not texts. */
	failure: Failure | null;
	/** An attempt may have arrived although no answer came. */
	unanswered: boolean;
	/** Counts the contents: the answer to an older one says nothing about a newer one. */
	rev: number;
}

export type NewEntry = Omit<OutboxEntry, 'state' | 'failure' | 'unanswered' | 'rev'> & {
	unanswered?: boolean;
};

export interface CacheRecord {
	user: string;
	/** Milliseconds since 1970. */
	at: number;
	value: unknown;
}

interface Schema extends DBSchema {
	outbox: { key: string; value: OutboxEntry };
	cache: { key: string; value: CacheRecord };
	lease: { key: string; value: { owner: string; until: number } };
}
type Database = IDBPDatabase<Schema>;
type Upgrade = (
	db: Database,
	tx: IDBPTransaction<Schema, ArrayLike<'outbox' | 'cache' | 'lease'>, 'versionchange'>
) => void | Promise<void>;

/**
 * One step per version, the first makes version 1. Never change a step that was released; add one. A step may empty the
 * cache; the outbox it only converts.
 */
export const UPGRADES: readonly Upgrade[] = [
	(db) => {
		db.createObjectStore('outbox', { keyPath: 'id' });
		db.createObjectStore('cache');
		db.createObjectStore('lease');
	}
];

/** The key of the record that says whose cache it is; without it nothing else is written. */
export const ACCOUNT = 'account';
export const stopsKey = (vehicle: string): string => `stops:${vehicle}`;

/** The newest stops of a vehicle, newest first. */
export interface CachedStops {
	stops: FuelStop[];
	/** There are older ones on the server. */
	more: boolean;
	months: unknown[];
}

/** Safari has been seen to never answer; nobody waits for that. */
const OPEN_MS = 5000;

export class StoreError extends Error {
	constructor(cause: unknown) {
		super('the device does not store anything', { cause });
		this.name = 'StoreError';
	}
}

const nameOf = (error: unknown): string =>
	typeof error === 'object' && error !== null && 'name' in error ? String(error.name) : '';

export class OfflineStore {
	#name: string;
	#upgrades: readonly Upgrade[];
	#opening: Promise<Database> | null = null;

	constructor(name: string = DB_NAME, upgrades: readonly Upgrade[] = UPGRADES) {
		this.#name = name;
		this.#upgrades = upgrades;
	}

	async #open(): Promise<Database> {
		const upgrades = this.#upgrades;
		const forget = () => (this.#opening = null);
		const opening = openDB<Schema>(this.#name, upgrades.length, {
			async upgrade(db, from, _to, tx) {
				for (const step of upgrades.slice(from)) await step(db, tx);
			},
			// A newer version of the app in another tab wants to update: make room. This tab opens again when it
			// needs to, and then fails honestly until it is loaded anew.
			blocking(_current, _next, event) {
				forget();
				(event.target as IDBDatabase).close();
			},
			terminated: forget
		});
		let timer: ReturnType<typeof setTimeout> | undefined;
		const late = new Promise<never>((_, reject) => {
			timer = setTimeout(() => reject(new Error('IndexedDB does not answer')), OPEN_MS);
		});
		try {
			return await Promise.race([opening, late]);
		} catch (error) {
			// It may still open; then nobody uses it.
			void opening.then(
				(db) => db.close(),
				() => undefined
			);
			throw error;
		} finally {
			clearTimeout(timer);
		}
	}

	/** Runs `action` on the database; once more on a new connection when the browser has cut the old one. */
	async #with<T>(action: (db: Database) => Promise<T>): Promise<T> {
		for (let attempt = 1; ; attempt += 1) {
			try {
				this.#opening ??= this.#open();
				return await action(await this.#opening);
			} catch (error) {
				this.#opening = null;
				const cut = ['InvalidStateError', 'UnknownError'].includes(nameOf(error));
				if (attempt > 1 || !cut) throw new StoreError(error);
			}
		}
	}

	/** One write of the outbox, all or nothing; the promise resolves when it is stored. */
	#write<T>(
		stores: ('outbox' | 'cache')[],
		action: (
			tx: IDBPTransaction<Schema, ('outbox' | 'cache' | 'lease')[], 'readwrite'>
		) => Promise<T>
	): Promise<T> {
		return this.#with(async (db) => {
			// strict: on the disk, not only handed to the system. A phone may lose power at the pump.
			const tx = db.transaction(stores as ('outbox' | 'cache' | 'lease')[], 'readwrite', {
				durability: 'strict'
			});
			// Handled here too, so a failed write is not reported a second time as an unhandled rejection.
			const done = tx.done;
			done.catch(() => undefined);
			try {
				const result = await action(tx);
				await done;
				return result;
			} catch (error) {
				try {
					tx.abort();
				} catch {
					// Over already.
				}
				throw error;
			}
		});
	}

	// ---- The outbox ----

	/** The stops of this account that wait, in no order. */
	async list(user: string): Promise<OutboxEntry[]> {
		const all = await this.#with((db) => db.getAll('outbox'));
		return all.filter((entry) => entry.user === user);
	}

	async get(user: string, id: string): Promise<OutboxEntry | null> {
		const entry = await this.#with((db) => db.get('outbox', id));
		return entry?.user === user ? entry : null;
	}

	/**
	 * Puts a stop into the outbox to be sent, or a corrected one in its place. `instead`: the ID it had before, when it
	 * needs a new one. A full disk: the cache makes room, it can be loaded again.
	 */
	async put(entry: NewEntry, instead?: string): Promise<OutboxEntry> {
		try {
			return await this.#put(entry, instead);
		} catch {
			await this.clearCache();
			return this.#put(entry, instead);
		}
	}

	#put(entry: NewEntry, instead?: string): Promise<OutboxEntry> {
		return this.#write(['outbox'], async (tx) => {
			const outbox = tx.objectStore('outbox');
			const before = await outbox.get(entry.id);
			const old = instead === undefined ? undefined : await outbox.get(instead);
			if ([before, old].some((other) => other && other.user !== entry.user)) {
				throw new Error('this stop belongs to another account');
			}
			const stored: OutboxEntry = {
				...entry,
				state: 'waiting',
				failure: null,
				unanswered: entry.unanswered ?? before?.unanswered ?? false,
				rev: (before?.rev ?? 0) + 1
			};
			await outbox.put(stored);
			if (old && instead !== undefined && instead !== entry.id) await outbox.delete(instead);
			return stored;
		});
	}

	/** Notes how an attempt went. Null: the entry is gone or has other contents by now, and nothing changes. */
	mark(
		entry: OutboxEntry,
		change: Partial<Pick<OutboxEntry, 'state' | 'failure' | 'unanswered'>>
	): Promise<OutboxEntry | null> {
		return this.#write(['outbox'], async (tx) => {
			const outbox = tx.objectStore('outbox');
			const now = await outbox.get(entry.id);
			if (now?.user !== entry.user || now.rev !== entry.rev) return null;
			const changed = { ...now, ...change };
			await outbox.put(changed);
			return changed;
		});
	}

	/** The server has the stop: it leaves the outbox and takes its place among the cached ones, in one step. */
	confirm(entry: OutboxEntry, stop: FuelStop): Promise<void> {
		return this.#write(['outbox', 'cache'], async (tx) => {
			const outbox = tx.objectStore('outbox');
			const now = await outbox.get(entry.id);
			if (now?.user === entry.user && now.rev === entry.rev) await outbox.delete(entry.id);
			const cache = tx.objectStore('cache');
			const key = stopsKey(entry.vehicle);
			const record = await cache.get(key);
			if (record?.user !== entry.user) return;
			const known = record.value as CachedStops;
			const stops = [...known.stops.filter(({ id }) => id !== stop.id), stop].sort(
				(a, b) => Date.parse(b.occurred_at) - Date.parse(a.occurred_at)
			);
			await cache.put({ ...record, value: { ...known, stops } }, key);
		});
	}

	/** Only when its owner says so, or when the form has taken it back. */
	discard(entry: Pick<OutboxEntry, 'id' | 'user' | 'rev'>): Promise<boolean> {
		return this.#write(['outbox'], async (tx) => {
			const outbox = tx.objectStore('outbox');
			const now = await outbox.get(entry.id);
			if (now?.user !== entry.user || now.rev !== entry.rev) return false;
			await outbox.delete(entry.id);
			return true;
		});
	}

	// ---- The cache: one account at a time ----

	/** Whose cache it is from now on; what another account left goes. */
	setAccount(user: string, value: unknown): Promise<void> {
		return this.#with(async (db) => {
			const tx = db.transaction('cache', 'readwrite');
			const before = await tx.store.get(ACCOUNT);
			if (before?.user !== user) await tx.store.clear();
			await tx.store.put({ user, at: Date.now(), value }, ACCOUNT);
			await tx.done;
		});
	}

	/** Nothing is written for an account whose cache was cleared meanwhile: an answer can come after signing out. */
	setCached(user: string, key: string, value: unknown): Promise<void> {
		return this.#with(async (db) => {
			const tx = db.transaction('cache', 'readwrite');
			if ((await tx.store.get(ACCOUNT))?.user === user) {
				await tx.store.put({ user, at: Date.now(), value }, key);
			}
			await tx.done;
		});
	}

	/** The same for one of many keys with a common start: only the `most` newest of them stay. */
	setOneOf(user: string, start: string, key: string, value: unknown, most: number): Promise<void> {
		return this.#with(async (db) => {
			const tx = db.transaction('cache', 'readwrite');
			if ((await tx.store.get(ACCOUNT))?.user === user) {
				const at = Date.now();
				const others: { key: string; at: number }[] = [];
				const range = IDBKeyRange.bound(start, `${start}\uffff`);
				for (
					let cursor = await tx.store.openCursor(range);
					cursor;
					cursor = await cursor.continue()
				)
					if (cursor.key !== start + key) others.push({ key: cursor.key, at: cursor.value.at });
				others.sort((a, b) => b.at - a.at);
				for (const old of others.slice(most - 1)) await tx.store.delete(old.key);
				await tx.store.put({ user, at, value }, start + key);
			}
			await tx.done;
		});
	}

	/** `user` left out: whoever used the app last. */
	async cached(key: string, user?: string): Promise<CacheRecord | null> {
		const record = await this.#with((db) => db.get('cache', key));
		return record && (user === undefined || record.user === user) ? record : null;
	}

	clearCache(): Promise<void> {
		return this.#with((db) => db.clear('cache'));
	}

	// ---- The lease ----

	/** Takes or extends the right to send; false while someone else has it. */
	lease(name: string, owner: string, ms: number, now: number = Date.now()): Promise<boolean> {
		return this.#with(async (db) => {
			const tx = db.transaction('lease', 'readwrite');
			const held = await tx.store.get(name);
			// A lease further in the future than any can be: the clock was changed.
			const valid = held && held.until > now && held.until <= now + ms;
			const mine = !valid || held.owner === owner;
			if (mine) await tx.store.put({ owner, until: now + ms }, name);
			await tx.done;
			return mine;
		});
	}

	release(name: string, owner: string): Promise<void> {
		return this.#with(async (db) => {
			const tx = db.transaction('lease', 'readwrite');
			if ((await tx.store.get(name))?.owner === owner) await tx.store.delete(name);
			await tx.done;
		});
	}

	async close(): Promise<void> {
		const opening = this.#opening;
		this.#opening = null;
		(await opening?.catch(() => null))?.close();
	}
}
