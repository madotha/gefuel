import { closes, Pull, type Limits } from './pull.ts';

/** Below this many px nobody can tell which way the finger goes. */
const SLOP = 10;
/** So many times further across than up or down: clearly across. Everything else scrolls the page. */
const STEEP = 1.7;
/** Past what lies under it there is nothing more to see: it gives a little. */
const RESIST = 6;
/** So long (ms) after a finger let go a click still belongs to it. */
const AFTER = 350;

/** Which way a finger goes, from its way so far; null: too early to tell. */
export function heading(across: number, down: number): 'across' | 'down' | null {
	if (Math.hypot(across, down) < SLOP) return null;
	return Math.abs(across) >= Math.abs(down) * STEEP ? 'across' : 'down';
}

/** Where the thing stands for a finger that has brought it to `offset`, with `size` px to uncover. */
export const uncovered = (offset: number, size: number): number =>
	offset <= size ? Math.max(0, offset) : size + (offset - size) / RESIST;

/** Let go: does it stay open? Far enough or fast enough, and not flicked back. */
export const staysOpen = (offset: number, size: number, speed: number, limits: Limits): boolean =>
	closes(offset, size, speed, limits);

/** Of several things only one is open: the next one closes the last. */
export class OneOpen {
	#close: (() => void) | null = null;

	opened(close: () => void): void {
		const last = this.#close;
		this.#close = close;
		if (last !== close) last?.();
	}

	closed(close: () => void): void {
		if (this.#close === close) this.#close = null;
	}
}

/**
 * The click of the finger that is down now, or was just lifted, does nothing. The next finger, or a scroll instead of a tap, ends
 * that.
 */
export function swallowClick(): void {
	const options = { capture: true } as const;
	const swallow = (click: Event) => {
		click.preventDefault();
		click.stopPropagation();
		end();
	};
	let clock: ReturnType<typeof setTimeout> | undefined;
	const lifted = () => {
		clearTimeout(clock);
		clock = setTimeout(end, AFTER);
	};
	const end = () => {
		clearTimeout(clock);
		removeEventListener('click', swallow, options);
		removeEventListener('pointerup', lifted, options);
		removeEventListener('pointercancel', end, options);
		removeEventListener('pointerdown', end, options);
	};
	addEventListener('click', swallow, options);
	addEventListener('pointerup', lifted, options);
	addEventListener('pointercancel', end, options);
	// Not the one that is being handled right now.
	setTimeout(() => {
		if (clock === undefined) addEventListener('pointerdown', end, options);
	});
}

export interface Swiped {
	/** Asked at the first touch. */
	enabled: () => boolean;
	/** The finger takes it: returns how far it is open, and how far it can be. */
	take: () => { offset: number; size: number };
	move: (offset: number) => void;
	/** Let go; `speed` is null when the browser took the finger away. */
	release: (offset: number, speed: number | null) => void;
	/** A tap that was no swipe. True: it is used up, and the click after it does nothing. */
	tap: () => boolean;
}

/**
 * Swiping `front` from right to left to uncover what lies under its right end, and back. It needs `touch-action: pan-y`: the
 * browser scrolls, and then takes the finger away. For fingers and pens; a mouse has other ways. Returns what ends it.
 */
export function swipeable(front: HTMLElement, swiped: Swiped): () => void {
	let stop: (() => void) | null = null;

	function down(event: PointerEvent) {
		if (stop || !event.isPrimary || event.pointerType === 'mouse' || !swiped.enabled()) return;
		const { pointerId: id, clientX: x, clientY: y } = event;
		let pull: Pull | null = null;
		let offset = 0;
		let size = 0;

		const moved = (next: PointerEvent) => {
			if (next.pointerId !== id) return;
			if (!pull) {
				const way = heading(next.clientX - x, next.clientY - y);
				if (way === null) return;
				if (way === 'down') return stop?.();
				const taken = swiped.take();
				size = taken.size;
				pull = new Pull(-x, event.timeStamp, taken.offset);
			}
			offset = uncovered(pull.to(-next.clientX, next.timeStamp), size);
			swiped.move(offset);
		};
		const ended = (last: PointerEvent) => {
			if (last.pointerId !== id) return;
			stop?.();
			const cancelled = last.type === 'pointercancel';
			if (pull) {
				// The end of a swipe is no tap on what is under the finger.
				swallowClick();
				swiped.release(offset, cancelled ? null : pull.speed(last.timeStamp));
			} else if (!cancelled && swiped.tap()) swallowClick();
		};
		addEventListener('pointermove', moved);
		addEventListener('pointerup', ended);
		addEventListener('pointercancel', ended);
		stop = () => {
			stop = null;
			removeEventListener('pointermove', moved);
			removeEventListener('pointerup', ended);
			removeEventListener('pointercancel', ended);
		};
	}

	front.addEventListener('pointerdown', down);
	return () => {
		stop?.();
		front.removeEventListener('pointerdown', down);
	};
}
