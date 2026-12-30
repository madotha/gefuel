import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, type PushDevice } from '#lib/api/client.ts';
import { checkAgain, checkPush } from './push.svelte.ts';

// The server has to know which session this browser belongs to: "sign out all other devices" ends the messages of every other one.

const ENDPOINT = 'https://push.example.org/one';
const KEY = 'AQID'; // 1, 2, 3
const subscription = {
	endpoint: ENDPOINT,
	options: { applicationServerKey: Uint8Array.from([1, 2, 3]).buffer },
	toJSON: () => ({ endpoint: ENDPOINT, keys: { p256dh: 'a', auth: 'b' } })
};
const registration = { pushManager: { getSubscription: async () => subscription } };

/** Whether the server has the device under the session of now. */
let linked = true;
let add = vi.spyOn(api, 'addPushDevice');
let ask = vi.spyOn(api, 'push');

beforeEach(() => {
	const kept = JSON.stringify({ user: 'mia', device: 'phone', endpoint: ENDPOINT });
	vi.stubGlobal('localStorage', { getItem: () => kept, setItem: () => undefined });
	vi.stubGlobal('navigator', {
		serviceWorker: {
			ready: Promise.resolve(registration),
			getRegistration: async () => registration
		}
	});
	vi.stubGlobal('Notification', { permission: 'granted' });
	vi.stubGlobal('window', { PushManager: class {}, Notification: class {} });
	linked = true;
	ask = vi.spyOn(api, 'push').mockImplementation(
		async () =>
			({
				enabled: true,
				public_key: KEY,
				devices: [{ id: 'phone', current: linked, paused: false }]
			}) as unknown as Awaited<ReturnType<typeof api.push>>
	);
	add = vi.spyOn(api, 'addPushDevice').mockImplementation(async () => {
		linked = true;
		return { id: 'phone' } as PushDevice;
	});
	checkAgain();
});
afterEach(() => {
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});

describe('the check of the push messages', () => {
	it('links the browser to the new session when the old one ran out in the open app', async () => {
		await checkPush('mia');
		expect(add).not.toHaveBeenCalled();
		// Signed out by the server, and in again without a reload.
		linked = false;
		checkAgain();
		await checkPush('mia');
		expect(add).toHaveBeenCalledOnce();
	});

	it('runs once per sign-in, and whoever asks meanwhile waits for it', async () => {
		linked = false;
		void checkPush('mia');
		await checkPush('mia');
		expect(linked).toBe(true);
		await checkPush('mia');
		expect(ask).toHaveBeenCalledOnce();
	});

	it('is done again when the server could not be asked', async () => {
		ask.mockRejectedValueOnce(new ApiError({ kind: 'network' }));
		linked = false;
		await checkPush('mia');
		expect(linked).toBe(false);
		await checkPush('mia');
		expect(linked).toBe(true);
	});
});
