import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { longPress } from './press.ts';

let windowEvents: EventTarget;
beforeEach(() => {
	vi.useFakeTimers();
	windowEvents = new EventTarget();
	for (const name of ['addEventListener', 'removeEventListener'] as const)
		vi.stubGlobal(name, windowEvents[name].bind(windowEvents));
});
afterEach(() => {
	vi.unstubAllGlobals();
	vi.useRealTimers();
});

const pointer = (type: string, more: object = {}) =>
	Object.assign(new Event(type, { cancelable: true }), {
		isPrimary: true,
		pointerType: 'touch',
		clientX: 50,
		clientY: 50,
		...more
	});

function row() {
	const element = new EventTarget();
	const held = vi.fn();
	longPress(element as HTMLElement, held);
	return { element, held };
}

it('counts after half a second, and the click of the release does nothing', () => {
	const { element, held } = row();
	element.dispatchEvent(pointer('pointerdown'));
	windowEvents.dispatchEvent(pointer('pointermove', { clientX: 53 }));
	vi.advanceTimersByTime(490);
	expect(held).not.toHaveBeenCalled();
	vi.advanceTimersByTime(20);
	expect(held).toHaveBeenCalledOnce();
	windowEvents.dispatchEvent(pointer('pointerup'));
	const click = new Event('click', { cancelable: true });
	windowEvents.dispatchEvent(click);
	expect(click.defaultPrevented).toBe(true);
	const next = new Event('click', { cancelable: true });
	windowEvents.dispatchEvent(next);
	expect(next.defaultPrevented).toBe(false);
});

it.each([
	['moving', 'pointermove', { clientY: 62 }],
	['a second finger', 'pointerdown', { isPrimary: false }],
	['letting go', 'pointerup', {}],
	['the browser that scrolls', 'pointercancel', {}]
])('is ended by %s', (_, type, more) => {
	const { element, held } = row();
	element.dispatchEvent(pointer('pointerdown'));
	vi.advanceTimersByTime(300);
	windowEvents.dispatchEvent(pointer(type, more));
	vi.advanceTimersByTime(1000);
	expect(held).not.toHaveBeenCalled();
});

it('leaves the mouse and its menu alone', () => {
	const { element, held } = row();
	element.dispatchEvent(pointer('pointerdown', { pointerType: 'mouse' }));
	const menu = new Event('contextmenu', { cancelable: true });
	windowEvents.dispatchEvent(menu);
	vi.advanceTimersByTime(1000);
	expect(menu.defaultPrevented).toBe(false);
	expect(held).not.toHaveBeenCalled();
});
