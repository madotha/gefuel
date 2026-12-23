import 'fake-indexeddb/auto';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, type CreateFuelStop, type Failure, type FuelStop } from '#lib/api/client.ts';
import { leaseLock, webLock, type Lock } from './lock.ts';
import type { OfflineStore } from './store.ts';
import { inOrder, PAUSES_MS, Sync, verdictOf, type Report } from './sync.ts';
import { freshStore, newEntry, stopFor } from './testing.ts';

afterEach(() => vi.restoreAllMocks());

const network: Failure = { kind: 'network' };
const problem = (status: number, code: string): Failure => ({
	kind: 'problem',
	status,
	code,
	requestId: null
});
const signedOut: Failure = { kind: 'unauthorized', code: 'unauthorized' };

/** The server's rules for a create with a known ID (architecture, section 4), for one account at a time. */
class Server {
	user = 'mia';
	stored = new Map<string, { vehicle: string; request: string; stop: FuelStop }>();
	requests: { user: string; vehicle: string; body: CreateFuelStop }[] = [];
	/** Answers of the next requests: a failure, 'lost' (stored, but the answer does not arrive), or null (as usual). */
	next: (Failure | 'lost' | null)[] = [];
	signedOut = false;
	online = true;
	/** How long an answer takes. */
	wait: () => Promise<void> = async () => undefined;

	whoami = async (): Promise<string> => {
		if (!this.online) throw new ApiError(network);
		if (this.signedOut) throw new ApiError(signedOut);
		return this.user;
	};

	send = async (vehicle: string, body: CreateFuelStop): Promise<FuelStop> => {
		if (!this.online) throw new ApiError(network);
		this.requests.push({ user: this.user, vehicle, body });
		await this.wait();
		const told = this.next.shift() ?? null;
		if (told !== null && told !== 'lost') throw new ApiError(told);
		const id = body.id ?? '';
		const request = JSON.stringify(body);
		const known = this.stored.get(id);
		if (known && known.vehicle !== vehicle) throw new ApiError(problem(409, 'id_taken'));
		if (known && known.request !== request) throw new ApiError(problem(409, 'stop_exists'));
		const stop = known?.stop ?? stopFor(body);
		this.stored.set(id, { vehicle, request, stop });
		if (told === 'lost') throw new ApiError(network);
		return stop;
	};
}

const alone: Lock = { run: async (action) => ({ ran: true, value: await action() }) };

function tab(server: Server, store: OfflineStore, lock: Lock = alone, user: string | null = 'mia') {
	const reports: Report[] = [];
	const timers: number[] = [];
	let now = 1_000_000;
	const sync = new Sync({
		store,
		lock,
		whoami: server.whoami,
		send: server.send,
		changed: () => undefined,
		finished: (report) => reports.push(report),
		timer: { set: (_, ms) => timers.push(ms), clear: () => undefined },
		now: () => now
	});
	sync.setUser(user);
	return { sync, reports, timers, later: (ms: number) => (now += ms) };
}

describe('every row of the table', () => {
	it.each<[string, Failure, ReturnType<typeof verdictOf>]>([
		['no answer', network, 'lost'],
		['429', { kind: 'retry', status: 429, code: 'x', seconds: 5 }, 'lost'],
		['503', { kind: 'retry', status: 503, code: '', seconds: null }, 'lost'],
		['500', problem(500, 'internal'), 'failed'],
		['502 of a proxy', problem(502, ''), 'lost'],
		['404 of a proxy', problem(404, ''), 'lost'],
		['401', signedOut, 'signed-out'],
		['password must change', { kind: 'password_change_required' }, 'signed-out'],
		['422', { kind: 'validation', errors: [] }, 'refused'],
		['403', problem(403, 'forbidden'), 'refused'],
		['404', problem(404, 'not_found'), 'refused'],
		['409', problem(409, 'odometer_out_of_order'), 'refused'],
		['409, known ID', problem(409, 'stop_exists'), 'refused'],
		['another 4xx', problem(400, 'invalid_body'), 'refused']
	])('%s', async (_, failure, verdict) => {
		expect(verdictOf(failure)).toBe(verdict);
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		server.next = [failure];
		const { sync, reports } = tab(server, store);
		await sync.run();
		// Whatever the server says: the stop is still there, with the same request.
		const [left] = await store.list('mia');
		expect(left).toMatchObject({ id: entry.id, body: entry.body, rev: 1 });
		expect(left.state).toBe(verdict === 'refused' ? 'refused' : 'waiting');
		expect(left.failure).toEqual(verdict === 'refused' ? failure : null);
		expect(reports[0].refused).toHaveLength(verdict === 'refused' ? 1 : 0);

		// Later the server takes it, unless the user has to act.
		await sync.run(true);
		expect(await store.list('mia')).toHaveLength(verdict === 'refused' ? 1 : 0);
		expect(server.stored.size).toBe(verdict === 'refused' ? 0 : 1);
	});

	it('201 or 200: only the stop itself takes it out of the outbox', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		// A page of a hotel's network that answers everything with "fine".
		const send = vi.spyOn(server, 'send').mockResolvedValueOnce({} as FuelStop);
		const { sync, reports } = tab(server, store);
		await sync.run();
		expect(await store.list('mia')).toHaveLength(1);
		expect(reports[0].pause).toBe('lost');
		send.mockRestore();
		await sync.run(true);
		expect(await store.list('mia')).toEqual([]);
		expect(server.stored.has(entry.id)).toBe(true);
	});
});

describe('no stop is stored twice or lost', () => {
	it('a lost answer: the same request again, and one stop', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		server.next = ['lost', 'lost'];
		const { sync } = tab(server, store);
		for (let i = 0; i < 3; i += 1) await sync.run(true);
		expect(server.requests.map(({ body }) => body)).toEqual([entry.body, entry.body, entry.body]);
		expect(server.stored.size).toBe(1);
		expect(await store.list('mia')).toEqual([]);
	});

	it('the app is closed in the middle of sending: the next start finds the stop and sends it again', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		server.wait = () => new Promise(() => undefined);
		void tab(server, store).sync.run();
		await vi.waitFor(() => expect(server.requests).toHaveLength(1));
		// It may have arrived: known also after the reload.
		expect((await store.get('mia', entry.id))?.unanswered).toBe(true);
		server.wait = async () => undefined;
		await tab(server, store).sync.run();
		expect(server.requests[1].body).toEqual(server.requests[0].body);
		expect(server.stored.size).toBe(1);
		expect(await store.list('mia')).toEqual([]);
	});

	it('the device cannot note that the stop arrived: it is sent once more, and the server knows it', async () => {
		const [server, store] = [new Server(), freshStore()];
		await store.put(newEntry());
		vi.spyOn(store, 'confirm').mockRejectedValueOnce(new Error('full'));
		const { sync } = tab(server, store);
		await sync.run();
		expect(await store.list('mia')).toHaveLength(1);
		await sync.run();
		expect(await store.list('mia')).toEqual([]);
		expect(server.stored.size).toBe(1);
	});

	it('corrected after an attempt that did arrive: the server says so, and nothing is overwritten', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		server.next = ['lost'];
		const { sync } = tab(server, store);
		await sync.run();
		await store.put(newEntry({ id: entry.id, body: { volume_l: '42' } }));
		await sync.run(true);
		expect(server.stored.get(entry.id)?.stop.volume_l).toBe('40.2');
		expect((await store.list('mia'))[0]).toMatchObject({
			state: 'refused',
			failure: { code: 'stop_exists' },
			body: { volume_l: '42' }
		});
	});

	it('remembers whether an earlier attempt may have arrived when the access is gone', async () => {
		const [server, store] = [new Server(), freshStore()];
		const [asked, never] = [await store.put(newEntry()), await store.put(newEntry())];
		await store.mark(asked, { unanswered: true });
		server.next = [problem(404, 'not_found'), problem(404, 'not_found')];
		await tab(server, store).sync.run();
		expect((await store.get('mia', asked.id))?.unanswered).toBe(true);
		expect((await store.get('mia', never.id))?.unanswered).toBe(false);
	});
});

/** Web Locks as the browser has them, as far as they are used here. */
function fakeLocks(): LockManager {
	let tail: Promise<unknown> = Promise.resolve();
	return {
		request: (_: string, options: LockOptions, action: () => Promise<unknown>) => {
			if (options.steal) return action();
			const turn = tail.then(() => {
				options.signal?.throwIfAborted();
				return action();
			});
			tail = turn.catch(() => undefined);
			return Promise.race([
				turn,
				new Promise((_, reject) => {
					options.signal?.addEventListener('abort', () => reject(options.signal?.reason));
				})
			]);
		}
	} as unknown as LockManager;
}

describe('two tabs', () => {
	const quick = async () => new Promise<void>((done) => setTimeout(done, 1));

	it.each([
		['Web Locks', () => webLock(fakeLocks())],
		['a lease in the database', (store: OfflineStore) => leaseLock(store, 'l', quick)]
	])('%s: one sends, the other finds nothing left', async (_, make) => {
		const [server, store] = [new Server(), freshStore()];
		server.wait = () => new Promise((done) => setTimeout(done, 20));
		const entries = [await store.put(newEntry()), await store.put(newEntry())];
		const lock = make(store);
		const [a, b] = [tab(server, store, lock), tab(server, store, lock)];
		const [first, second] = await Promise.all([
			a.sync.deliver(entries[0].id),
			b.sync.deliver(entries[0].id)
		]);
		await Promise.all([a.sync.run(), b.sync.run()]);
		expect(server.requests.map(({ body }) => body.id).sort()).toEqual(
			entries.map(({ id }) => id).sort()
		);
		expect([first.kind, second.kind].sort()).toEqual(['confirmed', 'gone']);
		expect(await store.list('mia')).toEqual([]);
	});

	it('a tab that died gives its lease back by itself; one that is busy is not waited for forever', async () => {
		const store = freshStore();
		expect(await store.lease('l', 'dead', 45_000, Date.now() - 50_000)).toBe(true);
		const lock = leaseLock(store, 'l', quick);
		expect(await lock.run(async () => 'mine', 100)).toEqual({ ran: true, value: 'mine' });
		await store.lease('l', 'busy', 45_000);
		const action = vi.fn();
		expect(await lock.run(action, 20)).toEqual({ ran: false });
		expect(action).not.toHaveBeenCalled();
	});

	it('a frozen tab does not hold up the others: its lock is taken away', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		const lock = webLock(fakeLocks());
		void lock.run(() => new Promise(() => undefined), 1000);
		const impatient: Lock = { run: (action) => lock.run(action, 20) };
		const { sync } = tab(server, store, impatient);
		expect(await sync.deliver(entry.id)).toMatchObject({ kind: 'confirmed' });
		expect(server.requests).toHaveLength(1);
	});

	it('the turn does not come: the stop waits, and that is what the form is told', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		const { sync } = tab(server, store, { run: async () => ({ ran: false }) });
		expect(await sync.deliver(entry.id)).toEqual({ kind: 'waiting', pause: 'lost' });
		expect(await store.list('mia')).toEqual([entry]);
	});

	it('even without any lock the server stores one stop', async () => {
		const [server, store] = [new Server(), freshStore()];
		await store.put(newEntry());
		await Promise.all([tab(server, store).sync.run(), tab(server, store).sync.run()]);
		expect(server.stored.size).toBe(1);
		expect(await store.list('mia')).toEqual([]);
	});
});

describe('accounts', () => {
	it('another account neither sends nor touches the stops; the same person does after signing in again', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		server.user = 'tom';
		await tab(server, store, alone, 'tom').sync.run();
		expect(server.requests).toEqual([]);
		server.user = 'mia';
		await tab(server, store).sync.run();
		expect(server.requests).toMatchObject([{ user: 'mia', body: { id: entry.id } }]);
	});

	it('someone else signed in in another tab: nothing is sent with their session', async () => {
		const [server, store] = [new Server(), freshStore()];
		const entry = await store.put(newEntry());
		const { sync, reports } = tab(server, store);
		server.user = 'tom';
		await sync.run();
		expect(server.requests).toEqual([]);
		expect(reports[0].pause).toBe('other-account');
		expect(await store.list('mia')).toEqual([entry]);
	});

	it('the session has expired: everything waits, no pause runs out, and it goes on after signing in', async () => {
		const [server, store] = [new Server(), freshStore()];
		const [a, b] = [await store.put(newEntry()), await store.put(newEntry())];
		server.signedOut = true;
		const { sync, timers, reports } = tab(server, store);
		expect(await sync.deliver(a.id)).toEqual({ kind: 'waiting', pause: 'signed-out' });
		expect(server.requests).toEqual([]);
		expect(timers).toEqual([]);
		expect(reports[0].pause).toBe('signed-out');
		server.signedOut = false;
		await sync.run();
		expect([...server.stored.keys()].sort()).toEqual([a.id, b.id].sort());
	});

	it('signing out in the middle of a run ends it before the next stop', async () => {
		const [server, store] = [new Server(), freshStore()];
		await store.put(newEntry());
		await store.put(newEntry());
		const { sync } = tab(server, store);
		server.wait = async () => sync.setUser(null);
		await sync.run();
		expect(server.requests).toHaveLength(1);
		expect(await store.list('mia')).toHaveLength(1);
	});
});

describe('order and pauses', () => {
	const at = (vehicle: string, day: string) =>
		newEntry({ vehicle, body: { occurred_at: `2026-03-${day}T10:00:00+01:00` } });

	it('the oldest first; a refused or failing stop does not hold up other vehicles', async () => {
		const [server, store] = [new Server(), freshStore()];
		const [k3, k1, k2, m1] = [
			at('kombi', '03'),
			at('kombi', '01'),
			at('kombi', '02'),
			at('moped', '04')
		];
		for (const entry of [k3, k1, k2, m1]) await store.put(entry);
		expect((await store.list('mia')).sort(inOrder).map(({ id }) => id)).toEqual(
			[k1, k2, k3, m1].map(({ id }) => id)
		);
		// The first is refused: the next goes. The second fails in the server: the third waits behind it.
		server.next = [problem(409, 'odometer_out_of_order'), problem(500, 'internal')];
		const { sync, reports } = tab(server, store);
		await sync.run();
		expect(server.requests.map(({ body }) => body.id)).toEqual([k1.id, k2.id, m1.id]);
		expect([...server.stored.keys()]).toEqual([m1.id]);
		expect(reports[0]).toMatchObject({ pause: 'lost', refused: [{ id: k1.id }] });
		expect(await store.list('mia')).toHaveLength(3);
	});

	it('the form waits for its own stop, whose vehicle comes first, and hears of a refusal', async () => {
		const [server, store] = [new Server(), freshStore()];
		const [other, older, mine] = [at('moped', '01'), at('kombi', '02'), at('kombi', '05')];
		for (const entry of [other, older, mine]) await store.put(entry);
		server.next = [null, problem(403, 'forbidden')];
		const { sync, reports } = tab(server, store);
		expect(await sync.deliver(mine.id)).toMatchObject({
			kind: 'refused',
			entry: { id: mine.id, failure: { code: 'forbidden' } }
		});
		await vi.waitFor(() => expect(reports).toHaveLength(1));
		expect(server.requests.map(({ body }) => body.id)).toEqual([older.id, mine.id, other.id]);
		// The one somebody waited for is not reported a second time.
		expect(reports[0].refused).toEqual([]);
		expect(reports[0].confirmed.map(({ id }) => id)).toEqual([older.id, other.id]);
	});

	it('without a connection it stops at the first stop, with growing pauses', async () => {
		const [server, store] = [new Server(), freshStore()];
		await store.put(newEntry());
		await store.put(newEntry());
		server.online = false;
		const { sync, timers } = tab(server, store);
		for (let i = 0; i < PAUSES_MS.length + 1; i += 1) await sync.run();
		expect(timers).toEqual([...PAUSES_MS, PAUSES_MS.at(-1)]);
		server.online = true;
		await sync.run();
		expect(server.stored.size).toBe(2);
	});

	it('waits as long as the server asks, except on a tap', async () => {
		const [server, store] = [new Server(), freshStore()];
		await store.put(newEntry());
		server.next = [{ kind: 'retry', status: 429, code: 'too_many_requests', seconds: 60 }];
		const { sync, timers, later } = tab(server, store);
		await sync.run();
		expect(timers).toEqual([60_000]);
		later(10_000);
		await sync.run();
		expect(server.requests).toHaveLength(1);
		expect(timers.at(-1)).toBe(50_000);
		await sync.run(true);
		expect(server.stored.size).toBe(1);
	});
});
