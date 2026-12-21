import { describe, expect, it } from 'vitest';
import type { Me } from './api/client.ts';
import { gate } from './gate.ts';

const me = (overrides: Partial<Me> = {}): Me => ({
	id: '0190f5d4-0000-7000-8000-000000000000',
	username: 'admin',
	display_name: 'Admin',
	is_admin: true,
	must_change_password: false,
	setup_pending: false,
	language: null,
	color_mode: 'system',
	...overrides
});

describe('gate', () => {
	it('sends visitors without a session to the login page', () => {
		const signedOut = { kind: 'unauthorized', code: 'unauthorized' } as const;
		expect(gate('/', null, signedOut)).toBe('/login');
		expect(gate('/setup', null, signedOut)).toBe('/login');
		expect(gate('/login', null, signedOut)).toBeNull();
	});

	it('keeps a session that must change its password on the password page', () => {
		const required = { kind: 'password_change_required' } as const;
		expect(gate('/', null, required)).toBe('/password');
		expect(gate('/setup', null, required)).toBe('/password');
		expect(gate('/password', null, required)).toBeNull();
	});

	it('leads an admin through the setup until it is finished', () => {
		const pending = me({ setup_pending: true });
		expect(gate('/', pending, null)).toBe('/setup');
		expect(gate('/login', pending, null)).toBe('/setup');
		expect(gate('/password', pending, null)).toBe('/setup');
		expect(gate('/setup', pending, null)).toBeNull();
	});

	it('sends a finished account home from the first-run pages', () => {
		expect(gate('/', me(), null)).toBeNull();
		expect(gate('/login', me(), null)).toBe('/');
		expect(gate('/setup', me(), null)).toBe('/');
		expect(gate('/password', me({ is_admin: false }), null)).toBe('/');
	});

	it('stays put when the server cannot be reached', () => {
		expect(gate('/', null, { kind: 'network' })).toBeNull();
		expect(gate('/login', null, { kind: 'network' })).toBeNull();
	});
});
