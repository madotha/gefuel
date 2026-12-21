import { describe, expect, it, vi } from 'vitest';
import { goToProvider } from './provider.ts';

describe('goToProvider', () => {
	it('opens http(s) addresses only', () => {
		const location = { assign: vi.fn() };
		expect(goToProvider('https://id.example.org/authorize?x=1', location)).toBe(true);
		expect(location.assign).toHaveBeenCalledWith('https://id.example.org/authorize?x=1');
		for (const url of ['javascript:alert(1)', 'data:text/html,x', 'not a url', '']) {
			expect(goToProvider(url, location)).toBe(false);
		}
		expect(location.assign).toHaveBeenCalledTimes(1);
	});
});
