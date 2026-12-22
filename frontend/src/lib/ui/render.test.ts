import { render } from 'svelte/server';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import {
	FormFooter,
	HeroCard,
	MonthHeader,
	NumberInput,
	SparklineTile,
	StatTile,
	StopRow,
	SwitchRow,
	Toast
} from './index.ts';

// The parts of the later steps (form, history, dashboard) are on no page yet: this keeps their markup honest until
// the browser tests of those steps cover them.
const text = (html: string) =>
	html
		.replace(/<[^>]+>/g, ' ')
		.replace(/\s+/g, ' ')
		.trim();

describe('components for the later steps', () => {
	it('a stop row shows one of three states', () => {
		const props = { href: '/history/1', amount: '10', currency: 'CHF', detail: 'd', date: 'x' };
		for (const kind of ['value', 'partial', 'pending'] as const) {
			const { body } = render(StopRow, { props: { ...props, status: { kind, text: kind } } });
			expect(body).toContain('href="/history/1"');
			expect(text(body)).toBe(`10 CHF ${kind} d x`);
		}
		expect(text(render(StopRow, { props }).body)).toBe('10 CHF d x');
	});

	it('a number row ties label, hint, note and error to the input', () => {
		const { body } = render(NumberInput, {
			props: { label: 'L', unit: 'km', hint: 'H', note: 'N', error: 'E', mode: 'numeric' }
		});
		const id = /<label for="([^"]+)"/.exec(body)?.[1];
		expect(body).toContain(`id="${id}"`);
		expect(body).toContain(`aria-describedby="${id}-error ${id}-below"`);
		expect(body).toContain('inputmode="numeric"');
		expect(body).toContain('aria-invalid="true"');
		expect(body).not.toContain('type="number"');
	});

	it('a switch row is a switch with a name and a hint', () => {
		const { body } = render(SwitchRow, { props: { label: 'L', hint: 'H', checked: true } });
		expect(body).toContain('role="switch"');
		expect(body).toMatch(/aria-labelledby="([^"]+)-label".*aria-describedby="\1-hint"/s);
		expect(body).toContain('checked');
	});

	it('hero card, tiles, month header and form footer show what they get and nothing else', () => {
		const hero = render(HeroCard, {
			props: {
				icon: 'fuel',
				title: 'T',
				meta: 'M',
				value: '1',
				unit: 'U',
				stats: [{ label: 'a', value: '2' }]
			}
		}).body;
		expect(text(hero)).toBe('T M 1 U a 2');
		expect(hero).not.toContain('<a');
		expect(text(render(StatTile, { props: { icon: 'drop', label: 'L', value: '3' } }).body)).toBe(
			'L 3'
		);
		expect(text(render(MonthHeader, { props: { title: 'T', count: 'C', total: 'S' } }).body)).toBe(
			'T C · S'
		);
		const spark = render(SparklineTile, {
			props: { icon: 'tag', label: 'L', note: 'N', values: [1, 2], description: 'from 1 to 2' }
		}).body;
		expect(spark).toContain('role="img" aria-label="from 1 to 2"');
		const footer = render(FormFooter, {
			props: {
				main: { label: 'A', value: '1' },
				children: createRawSnippet(() => ({ render: () => '<button>B</button>' }))
			}
		}).body;
		expect(text(footer)).toBe('A 1 B');
	});
});

describe('the message at the bottom', () => {
	const props = { closeLabel: 'Close', onclose: () => undefined };

	it('is a live region that is there before its text', () => {
		const { body } = render(Toast, { props: { ...props, message: null } });
		expect(body).toContain('role="status"');
		expect(text(body)).toBe('');
	});

	it('has a close button and at most one action', () => {
		const message = { text: 'Saved', action: { label: 'Undo', run: () => undefined } };
		const { body } = render(Toast, { props: { ...props, message } });
		expect(text(body)).toBe('Saved Undo');
		expect(body).toContain('aria-label="Close"');
		expect(body.match(/<button/g)).toHaveLength(2);
	});
});
