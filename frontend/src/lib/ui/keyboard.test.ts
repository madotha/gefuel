import { describe, expect, it } from 'vitest';
import { keyboardInset, keyboardOpen } from './keyboard.ts';

const phone = { layoutHeight: 667, visualHeight: 667, offsetTop: 0, scale: 1 };

describe('keyboardInset', () => {
	it('is what the keyboard covers, less what the page has moved up', () => {
		expect(keyboardInset(phone)).toBe(0);
		expect(keyboardInset({ ...phone, visualHeight: 367 })).toBe(300);
		expect(keyboardInset({ ...phone, visualHeight: 367, offsetTop: 120 })).toBe(180);
		expect(keyboardInset({ ...phone, visualHeight: 367, offsetTop: 300 })).toBe(0);
		expect(keyboardOpen({ ...phone, visualHeight: 367, offsetTop: 300 })).toBe(true);
	});

	it('does not take a browser bar or a zoomed page for a keyboard', () => {
		expect(keyboardInset({ ...phone, visualHeight: 610 })).toBe(0);
		const zoomed = { ...phone, visualHeight: 333, scale: 2 };
		expect(keyboardInset(zoomed)).toBe(0);
		expect(keyboardOpen(zoomed)).toBe(false);
	});
});
