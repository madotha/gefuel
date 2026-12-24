import type { Feel } from './values.ts';

const running = new WeakMap<Element, Animation>();

/**
 * One movement of an element. A newer one takes over at once: read where the element is (`whereIs`) before starting it.
 * True: it came to its end, and the element's own styles count again. False: another one took over.
 */
export async function move(
	element: Element,
	frames: Keyframe[],
	feel: Feel | null
): Promise<boolean> {
	halt(element);
	if (!feel) return true;
	const animation = element.animate(frames, { ...feel, fill: 'both' });
	running.set(element, animation);
	// Safari does not always tell that an animation is over: the end comes from a clock as well.
	let clock: ReturnType<typeof setTimeout> | undefined;
	await Promise.race([
		animation.finished.catch(() => {}),
		new Promise((done) => (clock = setTimeout(done, feel.duration + 50)))
	]);
	clearTimeout(clock);
	if (running.get(element) !== animation) return false;
	halt(element);
	return true;
}

/** Ends the movement where the element's own styles put it. */
export function halt(element: Element): void {
	const animation = running.get(element);
	running.delete(element);
	animation?.cancel();
}

/** A movement has the element right now. */
export const moving = (element: Element): boolean => running.has(element);

export interface Place {
	x: number;
	y: number;
	opacity: number;
}

/** Where a movement has brought the element by now, in px from its own place. */
export function whereIs(element: Element): Place {
	const { transform, opacity } = getComputedStyle(element);
	const [x = 0, y = 0] = /^matrix\(/.test(transform)
		? transform.slice(7, -1).split(',').slice(4).map(Number)
		: [];
	return { x, y, opacity: opacity === '' ? 1 : Number(opacity) };
}
