import { describe, expect, it, vi } from 'vitest';
import { heading, OneOpen, staysOpen, uncovered } from './swipe.ts';

describe('swiping', () => {
	it.each([
		['too short to tell', -6, 3, null],
		['to the left', -14, 4, 'across'],
		['back to the right', 14, -4, 'across'],
		['down', 2, 14, 'down'],
		['at a slant: the page scrolls', -14, 10, 'down']
	])('%s', (_, across, down, expected) => {
		expect(heading(across, down)).toBe(expected);
	});

	it('follows the finger, gives a little past the end, and never opens to the other side', () => {
		expect([-20, 0, 50, 100, 160].map((offset) => uncovered(offset, 100))).toEqual([
			0, 0, 50, 100, 110
		]);
	});

	const limits = { far: 0.5, fast: 0.4 };
	it.each([
		['a little', 30, 0.1, false],
		['half of it', 50, 0, true],
		['a short flick', 15, 0.8, true],
		['open, and flicked back', 90, -0.8, false],
		['open, and pushed back slowly', 20, -0.1, false],
		['far past the end', 130, 2, true]
	])('let go: %s', (_, offset, speed, expected) => {
		expect(staysOpen(offset, 100, speed, limits)).toBe(expected);
	});

	it('only one is open at a time', () => {
		const only = new OneOpen();
		const [first, second] = [vi.fn(), vi.fn()];
		only.opened(first);
		only.opened(first);
		expect(first).not.toHaveBeenCalled();
		only.opened(second);
		expect(first).toHaveBeenCalledOnce();
		// The first one is closed long since: that says nothing about the second.
		only.closed(first);
		only.opened(first);
		expect(second).toHaveBeenCalledOnce();
		only.closed(first);
		only.opened(second);
		expect(first).toHaveBeenCalledOnce();
	});
});
