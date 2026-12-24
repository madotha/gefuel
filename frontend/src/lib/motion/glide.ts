import { move } from './move.ts';
import { amount, feel } from './values.ts';

export interface Box {
	left: number;
	top: number;
	width: number;
	height: number;
}

/**
 * A marker on its way, like a drop: the front edge runs ahead, the back one follows, and it settles a little past its goal.
 * `trail`: how far the back edge is when the front one arrives; `over`: how far past the goal (0: not at all).
 */
export function glideFrames(from: Box, to: Box, trail: number, over: number): Keyframe[] {
	const axis = (start: number, size: number, goal: number, goalSize: number) => {
		const [a, b, c, d] = [start, start + size, goal, goal + goalSize];
		const way = (c + d - a - b) / 2;
		const late = (edge: number, end: number) => edge + (end - edge) * trail;
		return {
			stretched: way > 0 ? [late(a, c), d] : way < 0 ? [c, late(b, d)] : [c, d],
			past: [c + way * over, d + way * over]
		};
	};
	const x = axis(from.left, from.width, to.left, to.width);
	const y = axis(from.top, from.height, to.top, to.height);
	const frame = ([l = 0, r = 0]: number[], [t = 0, b = 0]: number[], offset: number): Keyframe => ({
		left: `${l}px`,
		top: `${t}px`,
		width: `${r - l}px`,
		height: `${b - t}px`,
		offset
	});
	return [
		frame([from.left, from.left + from.width], [from.top, from.top + from.height], 0),
		frame(x.stretched, y.stretched, 0.45),
		frame(x.past, y.past, 0.8),
		frame([to.left, to.left + to.width], [to.top, to.top + to.height], 1)
	];
}

function boxIn(host: HTMLElement, element: Element): Box {
	const [outer, inner] = [host.getBoundingClientRect(), element.getBoundingClientRect()];
	return {
		left: inner.left - outer.left - host.clientLeft + host.scrollLeft,
		top: inner.top - outer.top - host.clientTop + host.scrollTop,
		width: inner.width,
		height: inner.height
	};
}

/**
 * The chosen one of several carries its own mark in the app's styles, so nothing has to be measured while it rests. Only on
 * the way from one to the next the marker is shown (`data-gliding` on its parent, which places it) and the styles leave the
 * mark out. Call the function with the chosen element after every change.
 */
export function follow(marker: HTMLElement): (chosen: Element | null) => void {
	let last: Element | null = null;
	return (chosen) => {
		const before = last;
		last = chosen;
		const host = marker.parentElement;
		if (!host || !chosen || !before?.isConnected || before === chosen) return;
		const glide = feel('glide');
		if (!glide) return;
		// Still on its way: it goes on from where it is.
		const from = boxIn(host, host.hasAttribute('data-gliding') ? marker : before);
		const to = boxIn(host, chosen);
		if (from.width === 0 || to.width === 0) return;
		host.setAttribute('data-gliding', '');
		void move(
			marker,
			glideFrames(from, to, amount('glide-trail'), amount('glide-over')),
			glide
		).then((ended) => {
			if (ended) host.removeAttribute('data-gliding');
		});
	};
}
