import { describe, expect, it } from 'vitest';
import { parsePending } from './invitations/pending.ts';
import { TabValue } from './session-store.ts';
import { parseResume, resumeTarget, type Resume } from './sso/resume.ts';

function fakeStore() {
	const items = new Map<string, string>();
	return {
		items,
		getItem: (key: string) => items.get(key) ?? null,
		setItem: (key: string, value: string) => void items.set(key, value),
		removeItem: (key: string) => void items.delete(key)
	};
}

const text = (value: unknown) => (typeof value === 'string' ? value : null);

describe('a value kept in the browser tab', () => {
	it('is read once', () => {
		const store = fakeStore();
		const value = new TabValue('k', 30, text, () => store);
		value.keep('a', 1000);
		expect(value.peek(2000)).toBe('a');
		expect(value.take(2000)).toBe('a');
		expect(value.take(2000)).toBeNull();
		expect(store.items.size).toBe(0);
	});

	it('is gone after its time, and when the clock went back', () => {
		const store = fakeStore();
		const value = new TabValue('k', 30, text, () => store);
		value.keep('a', 0);
		expect(value.peek(30 * 60_000)).toBe('a');
		expect(value.peek(30 * 60_000 + 1)).toBeNull();
		expect(store.items.size).toBe(0);
		value.keep('a', 10 * 60_000);
		expect(value.peek(0)).toBeNull();
	});

	it('copes with damaged values and without storage', () => {
		const store = fakeStore();
		const value = new TabValue('k', 30, text, () => store);
		for (const stored of ['{', '5', 'null', '{"until":"x","value":"a"}']) {
			store.items.set('k', stored);
			expect(value.take(0)).toBeNull();
		}
		const without = new TabValue('k', 30, text, () => null);
		without.keep('a');
		expect(without.take()).toBeNull();
	});
});

describe('the invitation that waits for the sign-in', () => {
	it('is a token and nothing else', () => {
		expect(parsePending('abc_DEF-123')).toBe('abc_DEF-123');
		expect(parsePending('')).toBeNull();
		expect(parsePending({ token: 'abc' })).toBeNull();
	});
});

describe('what goes on after a step-up at the provider', () => {
	const add: Resume = {
		user: 'u1',
		vehicle: 'v1',
		action: { view: 'add', person: 'p1', search: 'le', role: 'read_only' }
	};

	it('keeps only what it knows', () => {
		expect(parseResume(add)).toEqual(add);
		const transfer = { user: 'u1', vehicle: 'v1', action: { view: 'transfer', person: 'p1' } };
		expect(parseResume(transfer)).toEqual(transfer);
		const link = { user: 'u1', vehicle: 'v1', action: { view: 'link', role: 'member' } };
		expect(parseResume(link)).toEqual(link);
		const toggle = {
			user: 'u1',
			vehicle: null,
			action: { view: 'switch', setting: 'share_by_link', on: false }
		};
		expect(parseResume(toggle)).toEqual(toggle);
		for (const wrong of [
			null,
			'x',
			{ ...add, user: 1 },
			{ ...add, action: { ...add.action, role: 'owner' } },
			{ ...add, vehicle: null },
			{ ...toggle, action: { view: 'switch', setting: 'invite_new_users', on: true } }
		]) {
			expect(parseResume(wrong)).toBeNull();
		}
	});

	it('leads back to the vehicle, for the same account and only from a step-up', () => {
		const from = (query: string, path = '/settings') =>
			new URL(`https://gefuel.example.org${path}${query}`);
		expect(resumeTarget(from('?oidc=reauthenticated'), 'u1', add)).toBe('v1');
		expect(resumeTarget(from('?oidc_error=denied'), 'u1', add)).toBe('v1');
		expect(resumeTarget(from('?oidc=linked'), 'u1', add)).toBeNull();
		expect(resumeTarget(from(''), 'u1', add)).toBeNull();
		expect(resumeTarget(from('?oidc=reauthenticated', '/admin'), 'u1', add)).toBeNull();
		expect(resumeTarget(from('?oidc=reauthenticated'), 'u2', add)).toBeNull();
		expect(resumeTarget(from('?oidc=reauthenticated'), 'u1', null)).toBeNull();
	});
});
