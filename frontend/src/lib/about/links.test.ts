import { describe, expect, it } from 'vitest';
import { plainAddress, releaseNotes } from './links.ts';

describe('links about the app', () => {
	it('leads to the notes of a released version, else to the list', () => {
		expect(releaseNotes('0.5.0', '0.5.1')).toBe(
			'https://github.com/madotha/gefuel/releases/tag/v0.5.0'
		);
		expect(releaseNotes('0.5.0', '0.5.0-dev')).toBe('https://github.com/madotha/gefuel/releases');
	});

	it('shows an address without the scheme', () => {
		expect(plainAddress('https://git.example.org/')).toBe('git.example.org');
		expect(plainAddress('https://git.example.org/me/fork')).toBe('git.example.org/me/fork');
	});
});
