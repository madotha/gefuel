import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import SourceLink from './SourceLink.svelte';

describe('the source link before the sign-in', () => {
	it('shows the address of a modified version, in a new tab', () => {
		const { body } = render(SourceLink, { props: { url: 'https://git.example.org/me/fork' } });
		expect(body).toContain('href="https://git.example.org/me/fork"');
		expect(body).toContain('target="_blank"');
		expect(body).toContain('rel="noopener noreferrer"');
	});

	it('shows nothing for Gefuel as published', () => {
		for (const url of [null, undefined])
			expect(render(SourceLink, { props: { url } }).body).not.toContain('<a');
	});
});
