import 'fake-indexeddb/auto';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	api,
	ApiError,
	request,
	type InstanceInfo,
	type Me,
	type Vehicle
} from '#lib/api/client.ts';
import { cacheTicket, clearCache, saveAccount } from '#lib/offline/cache.ts';
import { answers, lookAgain, wording } from './asking.ts';

const { refreshAll } = vi.hoisted(() => ({ refreshAll: vi.fn(async () => undefined) }));
vi.mock('$app/navigation', () => ({ refreshAll }));

// What a page change asks behind the page, and when the page hears of it.

const mia = { id: 'mia' } as Me;
const kombi = [{ id: 'kombi' }] as Vehicle[];
const network = new ApiError({ kind: 'network' });
const signedOut = new ApiError({ kind: 'unauthorized', code: 'unauthorized' });

let me: ReturnType<typeof vi.spyOn>;
let clock = Date.now();
/** What the answers behind the page said; a refresh that goes through changes it. */
let shown: string | null = null;
const refreshed = async () => void (shown = wording(await answers(fetch)));
beforeEach(() => {
	refreshAll.mockReset();
	refreshAll.mockImplementation(refreshed);
	vi.useFakeTimers({ toFake: ['Date'] });
	// Nothing found in the test before counts here.
	vi.setSystemTime((clock += 60_000));
	vi.spyOn(api, 'instance').mockResolvedValue({ instance_name: 'Test' } as InstanceInfo);
	me = vi.spyOn(api, 'me').mockResolvedValue(mia);
	vi.spyOn(api, 'vehicles').mockResolvedValue(kombi);
});
afterEach(() => {
	vi.useRealTimers();
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});

describe('asking behind the page', () => {
	it('draws nothing anew while the server says the same', async () => {
		shown = wording(await answers(fetch));
		await lookAgain(() => shown);
		expect(refreshAll).not.toHaveBeenCalled();
	});

	it('hands over what is new without asking twice, once and not for long', async () => {
		shown = wording(await answers(fetch));
		vi.mocked(api.vehicles).mockResolvedValue([]);
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledOnce();
		me.mockClear();
		expect((await answers(fetch)).vehicles).toMatchObject({ value: [] });
		expect(me).not.toHaveBeenCalled();
		vi.setSystemTime(Date.now() + 3_000);
		await answers(fetch);
		expect(me).toHaveBeenCalledOnce();
	});

	it('hears that the connection is gone, and that it is back; not again and again', async () => {
		shown = wording(await answers(fetch));
		await saveAccount({ me: mia, instance: null, vehicles: kombi }, cacheTicket());
		me.mockRejectedValue(network);
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledOnce();
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledOnce();
		me.mockResolvedValue(mia);
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledTimes(2);
	});

	it('keeps the page when the connection is gone and nothing on the device could stand in', async () => {
		await clearCache();
		shown = wording(await answers(fetch));
		me.mockRejectedValue(network);
		await lookAgain(() => shown);
		expect(refreshAll).not.toHaveBeenCalled();
	});

	it('asks again when something was changed meanwhile, also for whoever came later', async () => {
		shown = wording(await answers(fetch));
		vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(null, { status: 204 })));
		const change = () => request<void>('POST', '/api/v1/vehicles');
		const both = [...kombi, { id: 'moped' }] as Vehicle[];
		const old = Promise.withResolvers<Vehicle[]>();
		vi.mocked(api.vehicles).mockReturnValueOnce(old.promise).mockResolvedValue(both);
		const first = lookAgain(() => shown);
		await vi.waitFor(() => expect(api.vehicles).toHaveBeenCalledTimes(2));
		await change();
		const second = lookAgain(() => shown);
		// The answer from before the change.
		old.resolve([]);
		await Promise.all([first, second]);
		expect(shown).toContain('moped');
		expect(refreshAll).toHaveBeenCalledOnce();
	});

	it('asks again when another page came first and the refresh was dropped, but not for ever', async () => {
		shown = wording(await answers(fetch));
		vi.mocked(api.vehicles).mockResolvedValue([]);
		refreshAll.mockResolvedValueOnce(undefined);
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledTimes(2);
		refreshAll.mockClear();
		refreshAll.mockResolvedValue(undefined);
		vi.mocked(api.vehicles).mockResolvedValue(kombi);
		await lookAgain(() => shown);
		expect(refreshAll).toHaveBeenCalledTimes(3);
	});

	it('uses nothing found before a change', async () => {
		shown = wording(await answers(fetch));
		vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(null, { status: 204 })));
		vi.mocked(api.vehicles).mockResolvedValue([]);
		await lookAgain(() => shown);
		await request<void>('DELETE', '/api/v1/vehicles/kombi');
		me.mockClear();
		await answers(fetch);
		expect(me).toHaveBeenCalledOnce();
	});

	it('takes a session that ends between the two questions as ended', async () => {
		vi.mocked(api.vehicles).mockRejectedValue(signedOut);
		const { me: account, vehicles } = await answers(fetch);
		expect(account).toMatchObject({ status: 'rejected', reason: signedOut });
		expect(vehicles).toBeNull();
	});

	it('uses nothing found before the server turned somebody away', async () => {
		shown = wording(await answers(fetch));
		vi.mocked(api.vehicles).mockResolvedValue([]);
		await lookAgain(() => shown);
		vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(null, { status: 401 })));
		await expect(request('GET', '/api/v1/vehicles')).rejects.toBeInstanceOf(ApiError);
		me.mockRejectedValue(signedOut);
		expect((await answers(fetch)).me.status).toBe('rejected');
	});
});
