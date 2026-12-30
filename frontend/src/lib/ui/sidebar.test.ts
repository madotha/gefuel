import { describe, expect, it } from 'vitest';
import { fold, mostOf, movedTo, parseSidebar, type SidebarChoice } from './sidebar.ts';

const wide = { folded: false, byWindow: false, done: false };
const rail = { folded: true, byWindow: true, done: false };

describe('the sidebar on this device', () => {
	it('is read without anything it cannot be', () => {
		expect(parseSidebar('{"width":300,"folded":true,"new":1}')).toEqual({
			width: 300,
			folded: true
		});
		for (const nothing of [null, '', 'null', '7', '{"width":9999,"folded":"yes"}', '{"width":20}'])
			expect(parseSidebar(nothing)).toEqual({});
	});

	it('leaves the page its room', () => {
		expect(mostOf(1440)).toBe(480);
		expect(mostOf(1100)).toBe(450);
		expect(mostOf(700)).toBe(200);
	});

	it('follows the edge, and folds when it goes far to the left', () => {
		expect(movedTo({}, 320, wide)).toEqual({ width: 320 });
		expect(movedTo({ width: 320 }, 170, wide)).toEqual({ width: 200 });
		expect(movedTo({ width: 320 }, 120, wide)).toEqual({ width: 320, folded: true });
		expect(movedTo({ width: 200 }, 120, wide, { width: 320 })).toEqual({
			width: 320,
			folded: true
		});
		// From the rail with the pointer half way, with a key at once.
		expect(movedTo({}, 100, rail)).toEqual({});
		expect(movedTo({}, 180, rail)).toEqual({ width: 200, folded: false });
		expect(movedTo({}, 100, { ...rail, done: true })).toEqual({ width: 200, folded: false });
		expect(movedTo({}, 84, { ...rail, done: true })).toEqual({});
	});

	it('keeps no choice that is what the window does by itself', () => {
		const chosen: SidebarChoice = { width: 240, folded: true };
		expect(fold(chosen, false, false)).toEqual({ width: 240 });
		expect(fold({}, true, true)).toEqual({});
		expect(fold({}, false, true)).toEqual({ folded: false });
	});
});
