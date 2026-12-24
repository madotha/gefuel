import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { glideFrames } from './glide.ts';
import { stepsOf, type Spot } from './list.ts';
import { move, whereIs } from './move.ts';
import { closes, Pull } from './pull.ts';
import { shownByBrowser, turnFrames } from './turn.ts';
import { feel, milliseconds } from './values.ts';

afterEach(() => {
	vi.unstubAllGlobals();
	vi.useRealTimers();
});

describe('values', () => {
	const styles = (values: Record<string, string>, reduced = false) => {
		vi.stubGlobal('matchMedia', () => ({ matches: reduced }));
		vi.stubGlobal('document', { documentElement: {} });
		vi.stubGlobal('getComputedStyle', () => ({
			getPropertyValue: (name: string) => values[name] ?? ''
		}));
	};
	const sheet = { '--motion-in-time': '.24s', '--motion-in-curve': 'ease-out' };

	it('reads both units a build may write', () => {
		expect(['240ms', ' .24s ', '1s', '', 'fast'].map(milliseconds)).toEqual([240, 240, 1000, 0, 0]);
	});
	it('takes the way of moving from the styles', () => {
		styles(sheet);
		expect(feel('in')).toEqual({ duration: 240, easing: 'ease-out' });
		expect(feel('unknown')).toBeNull();
	});
	it('has none when less motion is asked for', () => {
		styles(sheet, true);
		expect(feel('in')).toBeNull();
	});
});

describe('move', () => {
	const feels = { duration: 200, easing: 'linear' };
	/** An element whose animations never tell that they are over, as sometimes in Safari. */
	function silent() {
		const animations: { cancel: ReturnType<typeof vi.fn> }[] = [];
		const animate = vi.fn(() => {
			const animation = { finished: new Promise(() => {}), cancel: vi.fn() };
			animations.push(animation);
			return animation;
		});
		return { element: { animate } as unknown as Element, animate, animations };
	}
	beforeEach(() => void vi.useFakeTimers());

	it('ends by the clock when the browser does not say so', async () => {
		const { element, animations } = silent();
		const ended = move(element, [], feels);
		await vi.advanceTimersByTimeAsync(300);
		expect(await ended).toBe(true);
		expect(animations[0]?.cancel).toHaveBeenCalledOnce();
	});
	it('gives way to a newer movement of the same element', async () => {
		const { element, animations } = silent();
		const first = move(element, [], feels);
		await vi.advanceTimersByTimeAsync(100);
		const second = move(element, [], feels);
		expect(animations[0]?.cancel).toHaveBeenCalledOnce();
		await vi.advanceTimersByTimeAsync(300);
		expect([await first, await second]).toEqual([false, true]);
	});
	it('without a way of moving it is at its end at once, also from the middle of a movement', async () => {
		const { element, animate, animations } = silent();
		const first = move(element, [], feels);
		expect(await move(element, [], null)).toBe(true);
		expect(animate).toHaveBeenCalledOnce();
		expect(animations[0]?.cancel).toHaveBeenCalledOnce();
		await vi.advanceTimersByTimeAsync(300);
		expect(await first).toBe(false);
	});
	it('reads where an element is', () => {
		const at = (transform: string) => {
			vi.stubGlobal('getComputedStyle', () => ({ transform, opacity: '0.5' }));
			return whereIs({} as Element);
		};
		expect(at('matrix(1, 0, 0, 1, 12, -3.5)')).toEqual({ x: 12, y: -3.5, opacity: 0.5 });
		expect(at('none')).toEqual({ x: 0, y: 0, opacity: 0.5 });
	});
});

describe('pulling', () => {
	const limits = { far: 0.35, fast: 0.6 };

	it('follows the finger down, and gives only a little upwards', () => {
		const pull = new Pull(100, 0);
		expect(pull.to(160, 16)).toBe(60);
		expect(pull.to(70, 32)).toBe(-5);
		expect(pull.to(-900, 48)).toBe(-24);
	});
	it('goes on from where it was taken', () => {
		expect(new Pull(100, 0, 80).to(110, 16)).toBe(90);
	});
	it('knows a flick from a finger that rested before it let go', () => {
		const pull = new Pull(0, 0);
		pull.to(20, 20);
		expect(pull.speed(25)).toBe(1);
		expect(pull.speed(200)).toBe(0);
	});
	it.each([
		['a little', 60, 0.1, false],
		['far', 150, 0, true],
		['a short flick', 30, 0.9, true],
		['far, but flicked back up', 150, -0.9, false],
		['upwards', -20, 0.9, false]
	])('%s', (_, offset, speed, expected) => {
		expect(closes(offset, 400, speed, limits)).toBe(expected);
	});
});

describe('a gliding marker', () => {
	const box = (left: number, top = 0) => ({ left, top, width: 100, height: 40 });
	const edges = (frames: Keyframe[]) =>
		frames.map(({ left, width }) => {
			const start = Number.parseFloat(String(left));
			return [start, start + Number.parseFloat(String(width))];
		});

	it('stretches with its front edge ahead, goes a little too far and settles', () => {
		expect(edges(glideFrames(box(0), box(200), 0.3, 0.02))).toEqual([
			[0, 100],
			[60, 300],
			[204, 304],
			[200, 300]
		]);
	});
	it('the same way back, and without overshoot when the app wants none', () => {
		expect(edges(glideFrames(box(200), box(0), 0.3, 0))).toEqual([
			[200, 300],
			[0, 240],
			[0, 100],
			[0, 100]
		]);
	});
	it('goes down like it goes across', () => {
		const [, stretched] = glideFrames(box(0), box(0, 100), 0.3, 0);
		expect(stretched).toMatchObject({ left: '0px', width: '100px', top: '30px', height: '110px' });
	});
});

describe('a list that changes', () => {
	/** Rows of 60 px in cards with a head of 40 px, in a window of 400 px. "a" is a card, "a1" a row in it. */
	const lay = (cards: Record<string, string[]>, from = 0, moved: Record<string, number> = {}) => {
		const spots = new Map<string, Spot<string>>();
		let top = from;
		for (const [card, rows] of Object.entries(cards)) {
			const add = (key: string, height: number, group: string | null) =>
				spots.set(key, { top, bottom: top + height, y: moved[key] ?? 0, opacity: 1, group });
			add(`${card} head`, 40, null);
			top += 40;
			add(card, rows.length * 60, null);
			for (const row of rows) {
				add(row, 60, card);
				top += 60;
			}
		}
		return spots;
	};
	const steps = (...[before, now]: ReturnType<typeof lay>[]) =>
		stepsOf(before, now, 400).map(({ key, y, opacity }) => `${key} ${y} ${opacity}`);
	const all = { a: ['a1', 'a2', 'a3'], b: ['b1', 'b2'] };
	const less = { a: ['a1', 'a3'], b: ['b1', 'b2'] };

	it('closes the gap: the rows below it, and the cards below as a whole', () => {
		expect(steps(lay(all), lay(less))).toEqual(['a3 60 1', 'b head 60 1', 'b 60 1']);
	});
	it('makes room for one that comes back, which fades in', () => {
		expect(steps(lay(less), lay(all))).toEqual(['a2 0 0', 'a3 -60 1', 'b head -60 1', 'b -60 1']);
	});
	it('goes on from where a movement has them', () => {
		const onTheWay = lay(less, 0, { a3: 45, 'b head': 45, b: 45 });
		expect(steps(onTheWay, lay(all))).toEqual(['a2 0 0', 'a3 -15 1', 'b head -15 1', 'b -15 1']);
	});
	it('leaves alone what stands: the same list again, and rows that were loaded below', () => {
		expect(steps(lay(all, 0, { a3: 20 }), lay(all))).toEqual([]);
		const more = { ...all, c: ['c1'] };
		// Below the window nobody sees it come.
		expect(steps(lay(all, 60), lay(more, 60))).toEqual([]);
		expect(steps(lay({ a: ['a1'] }), lay({ a: ['a1', 'a2'], b: ['b1'] }))).toEqual([
			'a2 0 0',
			'b head 0 0',
			'b 0 0'
		]);
	});
	it('does not move what is read when something changes above it, and not another list', () => {
		const long = { a: ['a1', 'a2', 'a3', 'a4', 'a5', 'a6'], b: ['b1'] };
		const shorter = { a: ['a1', 'a3', 'a4', 'a5', 'a6'], b: ['b1'] };
		expect(steps(lay(long, -200), lay(shorter, -200))).toEqual([]);
		expect(steps(lay(all), lay({ x: ['x1', 'x2'] }))).toEqual([]);
	});
});

describe('from page to page', () => {
	it('deeper comes from the right, back from the left, beside only fades', () => {
		const from = (way: 'in' | 'out' | 'across') => turnFrames(way, 0.2)[0];
		expect(from('in')).toEqual({
			transform: 'translateX(calc(1 * var(--motion-page-way)))',
			opacity: 0.2
		});
		expect(from('out')?.transform).toContain('calc(-1 *');
		// A `transform` would take along what is fixed to the window.
		expect(turnFrames('across', 0.2).some((frame) => 'transform' in frame)).toBe(false);
	});
	it('knows a swipe that the browser has shown already', () => {
		const event = (swiped?: boolean) => ({ hasUAVisualTransition: swiped }) as PopStateEvent;
		expect(shownByBrowser(event(true), 10)).toBe(true);
		expect(shownByBrowser(event(false), Infinity)).toBe(false);
		// An older Safari says nothing: only a step a click just asked for is surely no swipe.
		expect(shownByBrowser(event(), 10)).toBe(false);
		expect(shownByBrowser(event(), 2000)).toBe(true);
	});
});
