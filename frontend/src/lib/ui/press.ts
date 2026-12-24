import { swallowClick } from '#lib/motion/index.ts';

/** So long (ms) a finger rests before it counts. */
const HOLD = 500;
/** So many px it may tremble meanwhile. */
const SLOP = 8;

/**
 * A finger or pen that rests on `element`: runs `held` while it is still down, and its release is no tap any more. Moving, a second finger or
 * the browser taking the finger away end it. A mouse has a button of its own, whose menu stays. Returns what ends it.
 */
export function longPress(element: HTMLElement, held: () => void): () => void {
	let stop: (() => void) | null = null;
	let clock: ReturnType<typeof setTimeout> | undefined;

	function down(event: PointerEvent) {
		stop?.();
		if (!event.isPrimary || event.pointerType === 'mouse') return;
		const { pointerId: id, clientX: x, clientY: y } = event;
		const moved = (next: PointerEvent) => {
			// Only this finger: a mouse also moves when the page changes below it.
			if (next.pointerId === id && Math.hypot(next.clientX - x, next.clientY - y) > SLOP) stop?.();
		};
		// Another finger may land anywhere.
		const other = (next: PointerEvent) => {
			if (!next.isPrimary) stop?.();
		};
		const end = (last: PointerEvent) => {
			if (last.pointerId === id) stop?.();
		};
		// Android opens the menu of a link after the same time, and would take the finger away for it.
		const menu = (opened: Event) => opened.preventDefault();
		clock = setTimeout(() => {
			held();
			swallowClick();
			// Android's menu may come a moment later: until the finger is lifted there is none.
			removeEventListener('pointermove', moved);
		}, HOLD);
		addEventListener('pointermove', moved);
		addEventListener('pointerdown', other);
		addEventListener('pointerup', end);
		addEventListener('pointercancel', end);
		addEventListener('contextmenu', menu);
		stop = () => {
			stop = null;
			clearTimeout(clock);
			removeEventListener('pointermove', moved);
			removeEventListener('pointerdown', other);
			removeEventListener('pointerup', end);
			removeEventListener('pointercancel', end);
			removeEventListener('contextmenu', menu);
		};
	}

	element.addEventListener('pointerdown', down);
	return () => {
		// Not all of it: what was held may have taken the element away, and the finger is still down.
		clearTimeout(clock);
		element.removeEventListener('pointerdown', down);
	};
}
