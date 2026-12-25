import { describe, expect, it } from 'vitest';
import { adminTarget } from './sections.ts';

const from = (query: string, path = '/admin') =>
	new URL(`https://gefuel.example.org${path}${query}`);

describe('back from a step-up at the provider', () => {
	it('goes on with the page it started on', () => {
		expect(adminTarget(from('?oidc=reauthenticated'), '/admin/access')).toBe('/admin/access');
		expect(adminTarget(from('?oidc_error=denied'), '/admin/map')).toBe('/admin/map');
	});

	it('stays when nothing was kept, and on every other way there', () => {
		expect(adminTarget(from('?oidc=reauthenticated'), null)).toBeNull();
		expect(adminTarget(from(''), '/admin/access')).toBeNull();
		expect(adminTarget(from('?oidc=reauthenticated', '/settings'), '/admin/access')).toBeNull();
	});
});
