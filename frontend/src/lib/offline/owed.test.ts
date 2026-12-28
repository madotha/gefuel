import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, type Me } from '#lib/api/client.ts';
import { leavingToSignIn, oweSignOut, settleSignOut, signingIn, signOutOwed } from './owed.ts';

// Signing out without a connection: what is owed to the server, and what a sign-in in between does to it.

const mia = { id: 'mia' } as Me;
const network = new ApiError({ kind: 'network' });
const signedOut = new ApiError({ kind: 'unauthorized', code: 'unauthorized' });

const values = new Map<string, string>();
const storage = {
	getItem: (key: string) => values.get(key) ?? null,
	setItem: (key: string, value: string) => void values.set(key, value),
	removeItem: (key: string) => void values.delete(key)
};
let logout = vi.spyOn(api, 'logout');

beforeEach(() => {
	values.clear();
	vi.stubGlobal('localStorage', storage);
	vi.spyOn(api, 'me').mockResolvedValue(mia);
	logout = vi.spyOn(api, 'logout').mockResolvedValue(undefined);
});
afterEach(() => {
	vi.restoreAllMocks();
	vi.unstubAllGlobals();
});

/** The same code once more, as in a reloaded or a second tab: it shares the storage and the server. */
async function otherTab() {
	vi.resetModules();
	const client = await import('#lib/api/client.ts');
	Object.assign(client.api, { me: api.me, logout: api.logout });
	return import('./owed.ts');
}

describe('a sign-out the server has not heard of', () => {
	it('is owed until the server has answered, across a reload and another tab', async () => {
		oweSignOut('mia');
		logout.mockRejectedValue(network);
		expect(await settleSignOut(true)).toEqual({ kind: 'network' });
		// The app is loaded anew.
		const tab = await otherTab();
		expect(tab.signOutOwed()).toBe(true);
		logout.mockResolvedValue(undefined);
		expect(await tab.settleSignOut()).toBeNull();
		// Paid for every tab, and only once.
		expect(signOutOwed()).toBe(false);
		logout.mockClear();
		expect(await settleSignOut()).toBeNull();
		expect(logout).not.toHaveBeenCalled();
	});

	it('is done when there is no session any more', async () => {
		oweSignOut('mia');
		vi.mocked(api.me).mockRejectedValue(signedOut);
		expect(await settleSignOut()).toBeNull();
		oweSignOut('mia');
		logout.mockRejectedValue(signedOut);
		expect(await settleSignOut(true)).toBeNull();
		expect(signOutOwed()).toBe(false);
	});

	it.each([
		['is busy', { kind: 'retry', status: 503, code: 'busy', seconds: 5 }],
		['fails', { kind: 'problem', status: 500, code: 'internal', requestId: null }]
	] as const)('stays open when the server %s', async (_, failure) => {
		oweSignOut('mia');
		logout.mockRejectedValue(new ApiError(failure));
		expect(await settleSignOut()).toEqual(failure);
		expect(signOutOwed()).toBe(true);
	});

	it('ends a session that has to change its password, too', async () => {
		oweSignOut('mia');
		vi.mocked(api.me).mockRejectedValue(new ApiError({ kind: 'password_change_required' }));
		expect(await settleSignOut()).toBeNull();
		expect(logout).toHaveBeenCalledOnce();
	});

	it('leaves the session of somebody else alone', async () => {
		oweSignOut('mia');
		vi.mocked(api.me).mockResolvedValue({ id: 'tom' } as Me);
		expect(await settleSignOut()).toBeNull();
		expect(logout).not.toHaveBeenCalled();
		expect(signOutOwed()).toBe(false);
	});

	it('holds for the tab on a device that stores nothing, and when it was stored unreadable', async () => {
		values.set('gefuel.sign-out-owed', '{"us');
		expect(signOutOwed()).toBe(true);
		values.clear();
		vi.stubGlobal('localStorage', undefined);
		oweSignOut('mia');
		expect(signOutOwed()).toBe(true);
		expect(await settleSignOut()).toBeNull();
		expect(signOutOwed()).toBe(false);
	});
});

describe('a sign-in in between', () => {
	it('pays what is owed, and only when it succeeds', async () => {
		oweSignOut('mia');
		await expect(signingIn(() => Promise.reject(network))).rejects.toBe(network);
		expect(signOutOwed()).toBe(true);
		expect(await signingIn(async () => mia)).toBe(mia);
		// The same person again: the new session stays.
		expect(await settleSignOut()).toBeNull();
		expect(logout).not.toHaveBeenCalled();
	});

	it('and a sign-out sent by another tab never overlap', async () => {
		const tab = await otherTab();
		oweSignOut('mia');
		const answer = Promise.withResolvers<Me>();
		const login = signingIn(() => answer.promise);
		// The other tab starts while the server is still signing in.
		const other = tab.settleSignOut();
		await new Promise((done) => setTimeout(done, 20));
		expect(logout).not.toHaveBeenCalled();
		answer.resolve(mia);
		await login;
		expect(await other).toBeNull();
		expect(logout).not.toHaveBeenCalled();
	});

	it('at the provider starts only when nothing is owed any more', async () => {
		oweSignOut('mia');
		logout.mockRejectedValue(network);
		const start = vi.fn(async () => 'to the provider');
		await expect(leavingToSignIn(start)).rejects.toMatchObject({ failure: { kind: 'network' } });
		expect(start).not.toHaveBeenCalled();
		logout.mockResolvedValue(undefined);
		expect(await leavingToSignIn(start)).toBe('to the provider');
		expect(signOutOwed()).toBe(false);
	});
});
