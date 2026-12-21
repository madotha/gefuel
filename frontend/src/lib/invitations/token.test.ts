import { describe, expect, it } from 'vitest';
import { tokenFromHash } from './token.ts';

describe('tokenFromHash', () => {
	it('reads the token from the fragment', () => {
		expect(tokenFromHash('#abc_DEF-123')).toBe('abc_DEF-123');
		expect(tokenFromHash('#a%20b')).toBe('a b');
	});

	it('returns null for no token or a damaged fragment', () => {
		expect(tokenFromHash('')).toBeNull();
		expect(tokenFromHash('#')).toBeNull();
		expect(tokenFromHash('#%E0%A4%A')).toBeNull();
		expect(tokenFromHash('#%')).toBeNull();
	});
});
