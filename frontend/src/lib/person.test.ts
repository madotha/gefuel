import { describe, expect, it } from 'vitest';
import { handle } from './person.ts';

describe('handle', () => {
	it('names the account below the display name', () => {
		expect(handle({ display_name: 'Lea Muster', username: 'lea' })).toBe('@lea');
	});
	it('is empty when the display name is the username', () => {
		expect(handle({ display_name: 'lea', username: 'lea' })).toBe('');
	});
});
