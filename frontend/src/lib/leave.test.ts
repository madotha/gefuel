import { describe, expect, it } from 'vitest';
import { hold, isHeld, leadsBack, leaveThen } from './leave.ts';

describe('leaving open forms', () => {
	it('goes on at once when nothing is open', () => {
		let gone = false;
		leaveThen(() => (gone = true));
		expect(gone).toBe(true);
	});

	it('closes from the top down, and stops where the user stays', () => {
		const seen: string[] = [];
		let stay = true;
		const releaseEdit = hold((next) => {
			seen.push('edit');
			if (!stay) next();
		});
		const releaseNew = hold((next) => {
			seen.push('new');
			next();
		});
		leaveThen(() => seen.push('gone'));
		expect(seen).toEqual(['new', 'edit']);
		releaseNew();
		stay = false;
		leaveThen(() => seen.push('gone'));
		expect(seen).toEqual(['new', 'edit', 'edit', 'gone']);
		releaseEdit();
		expect(isHeld()).toBe(false);
	});

	it('stays open for a link only when the form on top says so', () => {
		const link = {} as Element;
		expect(leadsBack(link)).toBe(false);
		const release = hold(
			() => {},
			(one) => one === link
		);
		expect(leadsBack(link)).toBe(true);
		expect(leadsBack({} as Element)).toBe(false);
		const releaseTop = hold(() => {});
		expect(leadsBack(link)).toBe(false);
		releaseTop();
		release();
	});
});
