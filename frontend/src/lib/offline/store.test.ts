import 'fake-indexeddb/auto';
import { openDB } from 'idb';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { FuelStop } from '#lib/api/client.ts';
import {
	ACCOUNT,
	OfflineStore,
	StoreError,
	stopsKey,
	UPGRADES,
	type CachedStops,
	type OutboxEntry
} from './store.ts';
import { freshStore, newEntry, stopFor } from './testing.ts';

afterEach(() => vi.restoreAllMocks());

const full = () => {
	throw new DOMException('full', 'QuotaExceededError');
};

describe('the outbox', () => {
	it('belongs to one account: another one sees, changes and deletes nothing', async () => {
		const store = freshStore();
		const mine = await store.put(newEntry());
		expect(await store.list('tom')).toEqual([]);
		expect(await store.get('tom', mine.id)).toBeNull();
		expect(await store.mark({ ...mine, user: 'tom' }, { state: 'refused' })).toBeNull();
		expect(await store.discard({ ...mine, user: 'tom' })).toBe(false);
		await expect(store.put(newEntry({ id: mine.id, user: 'tom' }))).rejects.toThrow(StoreError);
		await store.confirm({ ...mine, user: 'tom' }, stopFor(mine.body));
		await store.setAccount('tom', {});
		await store.clearCache();
		expect(await store.list('mia')).toEqual([mine]);
	});

	it('an answer about older contents changes nothing', async () => {
		const store = freshStore();
		const first = await store.put(newEntry());
		const second = await store.put(newEntry({ id: first.id, body: { volume_l: '42' } }));
		expect(second.rev).toBe(2);
		expect(await store.mark(first, { state: 'refused' })).toBeNull();
		expect(await store.discard(first)).toBe(false);
		await store.confirm(first, stopFor(first.body));
		expect(await store.list('mia')).toEqual([second]);
	});

	it('a corrected stop keeps that an earlier attempt may have arrived; a new ID takes the place in one step', async () => {
		const store = freshStore();
		const first = await store.put(newEntry());
		await store.mark(first, { unanswered: true, state: 'refused' });
		const again = await store.put(newEntry({ id: first.id }));
		expect(again).toMatchObject({ unanswered: true, state: 'waiting', failure: null });
		const other = await store.put(newEntry(), first.id);
		expect(other.unanswered).toBe(false);
		expect(await store.list('mia')).toEqual([other]);
	});

	it('a full disk: the cache makes room, and if that is not enough nobody is told that it is stored', async () => {
		const store = freshStore();
		const kept = await store.put(newEntry());
		await store.setAccount('mia', { me: 1 });
		const put = vi.spyOn(IDBObjectStore.prototype, 'put').mockImplementationOnce(full);
		const second = await store.put(newEntry());
		expect(await store.list('mia')).toHaveLength(2);
		expect(await store.cached(ACCOUNT)).toBeNull();

		put.mockImplementation(full);
		await expect(store.put(newEntry())).rejects.toThrow(StoreError);
		// Not even a correction may take the old one away.
		await expect(store.put(newEntry(), kept.id)).rejects.toThrow(StoreError);
		put.mockRestore();
		expect((await store.list('mia')).map(({ id }) => id).sort()).toEqual(
			[kept.id, second.id].sort()
		);
	});

	it('without IndexedDB everything fails instead of pretending', async () => {
		const open = vi.spyOn(indexedDB, 'open').mockImplementation(() => {
			throw new DOMException('no', 'SecurityError');
		});
		const store = freshStore();
		await expect(store.put(newEntry())).rejects.toThrow(StoreError);
		await expect(store.list('mia')).rejects.toThrow(StoreError);
		// Only for a moment: the next try is a new one.
		open.mockRestore();
		await store.put(newEntry());
		expect(await store.list('mia')).toHaveLength(1);
	});
});

describe('the versions of the database', () => {
	it('version 1 stays readable as it was released', async () => {
		// Exactly what 0.4.0 stores. If this fails, stops that wait on phones are at stake: add an upgrade step instead.
		const name = 'released-1';
		const db = await openDB(name, 1, {
			upgrade(database) {
				database.createObjectStore('outbox', { keyPath: 'id' });
				database.createObjectStore('cache');
				database.createObjectStore('lease');
			}
		});
		const entry: OutboxEntry = {
			id: '019cce5e-0000-7000-8000-000000000001',
			user: 'mia',
			vehicle: 'kombi',
			vehicle_name: 'Kombi',
			vehicle_currency: 'CHF',
			body: {
				id: '019cce5e-0000-7000-8000-000000000001',
				occurred_at: '2026-03-08T14:30:00+01:00',
				odometer_km: '48215',
				volume_l: '40.2',
				price_entry: 'total',
				pump_total: '74.1'
			},
			saved_at: '2026-03-08T13:31:00Z',
			state: 'refused',
			failure: { kind: 'validation', errors: [{ field: 'fx_rate', code: 'fx_rate_required' }] },
			unanswered: true,
			rev: 3
		};
		await db.put('outbox', entry);
		db.close();
		expect(await new OfflineStore(name).list('mia')).toEqual([entry]);
	});

	it('a later version of the app keeps the outbox, also while an older tab is open', async () => {
		const old = freshStore();
		const entry = await old.put(newEntry());
		const name = (await indexedDB.databases()).at(-1)?.name ?? '';
		const later = new OfflineStore(name, [
			...UPGRADES,
			async (db, tx) => {
				await tx.objectStore('cache').clear();
				db.createObjectStore('more' as 'cache');
			}
		]);
		expect(await later.list('mia')).toEqual([entry]);
		// The old tab cannot read it any more, and says so instead of losing something.
		await expect(old.put(newEntry())).rejects.toThrow(StoreError);
		expect(await later.list('mia')).toEqual([entry]);
	});
});

describe('the cache', () => {
	const stops = (...list: FuelStop[]): CachedStops => ({ stops: list, more: false, months: [] });

	it('holds one account, and nothing is written after it was cleared', async () => {
		const store = freshStore();
		await store.setCached('mia', 'x', 1);
		expect(await store.cached('x')).toBeNull();
		await store.setAccount('mia', 'account');
		await store.setCached('mia', 'x', 1);
		expect((await store.cached('x', 'mia'))?.value).toBe(1);
		expect(await store.cached('x', 'tom')).toBeNull();
		await store.setCached('tom', 'x', 2);
		expect((await store.cached('x', 'mia'))?.value).toBe(1);
		await store.setAccount('tom', 'account');
		expect(await store.cached('x')).toBeNull();
		await store.clearCache();
		await store.setCached('tom', 'x', 2);
		expect(await store.cached('x')).toBeNull();
	});

	it('a confirmed stop moves from the outbox to its place among the stored ones', async () => {
		const store = freshStore();
		const at = (day: string) =>
			stopFor(newEntry({ body: { occurred_at: `2026-03-${day}T10:00:00Z` } }).body);
		const [older, newer] = [at('01'), at('20')];
		await store.setAccount('mia', {});
		await store.setCached('mia', stopsKey('kombi'), stops(newer, older));
		const entry = await store.put(newEntry());
		const stored = stopFor(entry.body);
		await store.confirm(entry, stored);
		expect(await store.list('mia')).toEqual([]);
		const cached = (await store.cached(stopsKey('kombi'), 'mia'))?.value as CachedStops;
		expect(cached.stops.map(({ id }) => id)).toEqual([newer.id, stored.id, older.id]);
	});
});
