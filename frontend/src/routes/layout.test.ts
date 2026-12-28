import 'fake-indexeddb/auto';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, type InstanceInfo, type Me, type Vehicle } from '#lib/api/client.ts';
import {
	chooseVehicleHere,
	clearCache,
	savedAccount,
	stationsOf,
	vehicleChosenHere
} from '#lib/offline/cache.ts';
import { device } from '#lib/offline/device.ts';
import { oweSignOut } from '#lib/offline/owed.ts';
import { newEntry } from '#lib/offline/testing.ts';
import { lookAt, lookedAt } from '#lib/vehicles/looking.ts';
import { load } from './+layout.ts';

// The start of the app with and without a connection: who it opens for, and what stays on the device.

const mia = { id: 'mia', default_vehicle_id: 'kombi' } as Me;
const tom = { id: 'tom', default_vehicle_id: null } as Me;
const vehicles = [{ id: 'kombi' }, { id: 'moped' }] as Vehicle[];
const network = new ApiError({ kind: 'network' });
const signedOut = new ApiError({ kind: 'unauthorized', code: 'unauthorized' });

const values = new Map<string, string>();
beforeEach(async () => {
	vi.stubGlobal('localStorage', {
		getItem: (key: string) => values.get(key) ?? null,
		setItem: (key: string, value: string) => values.set(key, value),
		removeItem: (key: string) => values.delete(key)
	});
	await clearCache();
	online(mia);
});
afterEach(() => {
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});

function online(me: Me) {
	vi.spyOn(api, 'instance').mockResolvedValue({ instance_name: 'Test' } as InstanceInfo);
	vi.spyOn(api, 'me').mockResolvedValue(me);
	vi.spyOn(api, 'vehicles').mockResolvedValue(vehicles);
}
function failing(error: Error) {
	vi.spyOn(api, 'instance').mockRejectedValue(error);
	vi.spyOn(api, 'me').mockRejectedValue(error);
}
const start = (path = '/') =>
	load({ url: new URL(`http://localhost${path}`), fetch, untrack: (read) => read() });
const stored = () => vi.waitFor(async () => expect(await savedAccount()).not.toBeNull());

describe('the start of the app', () => {
	it('without a connection it opens for whoever used it last, with their vehicles', async () => {
		failing(network);
		expect(await start()).toMatchObject({ me: null, vehicles: null, offline: false });
		online(mia);
		expect(await start()).toMatchObject({ me: mia, offline: false });
		await stored();
		failing(network);
		expect(await start()).toMatchObject({ me: mia, vehicles, offline: true });
		// The server is busy: the same. Only the vehicles missing: those of the last time.
		failing(new ApiError({ kind: 'retry', status: 503, code: '', seconds: null }));
		expect(await start()).toMatchObject({ me: mia, offline: true });
		online(mia);
		vi.spyOn(api, 'vehicles').mockRejectedValue(network);
		expect(await start()).toMatchObject({ me: mia, vehicles, offline: true });
	});

	it('an ended session clears the copies, not the stops that wait', async () => {
		await start();
		await stored();
		const entry = await device.put(newEntry());
		failing(signedOut);
		await expect(start()).rejects.toMatchObject({ location: '/login' });
		expect(await savedAccount()).toBeNull();
		expect(await device.list('mia')).toEqual([entry]);
		// Nobody is let in without a connection now.
		failing(network);
		expect((await start()).me).toBeNull();
	});

	it('nobody is signed in while a sign-out is owed, and the server hears of it first', async () => {
		await start();
		await stored();
		oweSignOut('mia');
		const logout = vi.spyOn(api, 'logout').mockRejectedValue(network);
		// Another tab may have left copies, and the session still answers: neither opens the app.
		expect(await start()).toMatchObject({
			me: null,
			vehicles: null,
			offline: false,
			failure: { kind: 'network' }
		});
		expect(await savedAccount()).toBeNull();
		const asked: string[] = [];
		logout.mockImplementation(async () => void asked.push('sign out'));
		vi.mocked(api.vehicles).mockImplementation(async () => (asked.push('vehicles'), vehicles));
		await start();
		expect(asked).toEqual(['sign out', 'vehicles']);
	});

	it('another account takes over the copies, and an answer from before signing out is not stored', async () => {
		await start();
		await stored();
		online(tom);
		await start();
		await vi.waitFor(async () => expect((await savedAccount())?.me.id).toBe('tom'));

		const answers = Promise.withResolvers<Vehicle[]>();
		vi.spyOn(api, 'vehicles').mockReturnValue(answers.promise);
		const late = start();
		await clearCache();
		answers.resolve(vehicles);
		await late;
		await new Promise((done) => setTimeout(done, 20));
		expect(await savedAccount()).toBeNull();
	});

	it('a vehicle chosen without a connection stays chosen, and the server hears of it', async () => {
		await start();
		await stored();
		expect(chooseVehicleHere('mia', 'moped')).toBe(true);
		failing(network);
		expect((await start()).me?.default_vehicle_id).toBe('moped');
		online(mia);
		const set = vi.spyOn(api, 'setDefaultVehicle').mockRejectedValueOnce(network);
		expect((await start()).me?.default_vehicle_id).toBe('moped');
		set.mockResolvedValue({ ...mia, default_vehicle_id: 'moped' });
		expect((await start()).me?.default_vehicle_id).toBe('moped');
		expect(vehicleChosenHere('mia')).toBeNull();
		// Not for another account, and not for a vehicle that is gone.
		chooseVehicleHere('mia', 'gone');
		expect(vehicleChosenHere('tom')).toBeNull();
		set.mockRejectedValue(new ApiError({ kind: 'validation', errors: [] }));
		expect((await start()).me?.default_vehicle_id).toBe('kombi');
		expect(vehicleChosenHere('mia')).toBeNull();
	});
});

describe('an archived vehicle somebody looks at', () => {
	const polo = { id: 'polo', archived: { reason: 'sold', date: '2026-12-03' } } as Vehicle;
	const withPolo = (list: Vehicle[] = [...vehicles, polo]) =>
		vi.spyOn(api, 'vehicles').mockResolvedValue(list);

	it('takes the place of the default vehicle in the app, and nowhere else', async () => {
		withPolo();
		const set = vi.spyOn(api, 'setDefaultVehicle');
		lookAt('mia', 'polo');
		expect(await start()).toMatchObject({ me: { default_vehicle_id: 'polo' }, defaultId: 'kombi' });
		await stored();
		expect((await savedAccount())?.me.default_vehicle_id).toBe('kombi');
		expect(set).not.toHaveBeenCalled();
		// Without a connection too.
		failing(network);
		expect(await start()).toMatchObject({ me: { default_vehicle_id: 'polo' }, offline: true });
	});

	it.each([
		['is in use again', [...vehicles, { id: 'polo' } as Vehicle]],
		['is gone', vehicles]
	])('ends when it %s', async (_, list) => {
		withPolo(list);
		lookAt('mia', 'polo');
		expect((await start()).me?.default_vehicle_id).toBe('kombi');
		expect(lookedAt('mia')).toBeNull();
	});

	it('ends on signing out, and is not for another account', async () => {
		withPolo();
		lookAt('tom', 'polo');
		expect((await start()).me?.default_vehicle_id).toBe('kombi');
		lookAt('mia', 'polo');
		await clearCache();
		expect(lookedAt('mia')).toBeNull();
	});

	it('is never the default vehicle by itself', async () => {
		withPolo();
		vi.spyOn(api, 'me').mockResolvedValue({ ...mia, default_vehicle_id: 'polo' });
		expect(await start()).toMatchObject({ me: { default_vehicle_id: null }, defaultId: null });
	});
});

it('stations come from the device only without an answer of the server', async () => {
	await start();
	await stored();
	const names = ['Dorf', 'Hauptstrasse', 'Am  Dorfplatz'].map((name) => ({ name }));
	await device.setCached('mia', 'stations:kombi', names);
	const ask = vi.spyOn(api, 'stations').mockRejectedValue(network);
	const found = await stationsOf('mia', 'kombi', 'dorf', 5);
	expect(found.map(({ name }) => name)).toEqual(['Dorf', 'Am  Dorfplatz']);
	await expect(stationsOf('mia', 'moped', '', 5)).rejects.toBe(network);
	await expect(stationsOf('tom', 'kombi', '', 5)).rejects.toBe(network);
	const gone = new ApiError({ kind: 'problem', status: 404, code: 'not_found', requestId: null });
	ask.mockRejectedValue(gone);
	await expect(stationsOf('mia', 'kombi', '', 5)).rejects.toBe(gone);
});
