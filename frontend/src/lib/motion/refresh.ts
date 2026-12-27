/** Below this many px it is a tap that was not quite still. */
const SLOP = 10;

export interface Refreshing {
	/** Asked at the first touch, with what is under the finger. */
	enabled: (under: Element) => boolean;
	/** The way in px from which letting go refreshes. */
	far: () => number;
	/** The share of that way: 0 where it began, from 1 on letting go refreshes. */
	move: (share: number) => void;
	/** Let go; `go`: far enough. Not when the system took the finger away. */
	release: (go: boolean) => void;
}

/** Something around `element` that takes the finger itself: a list that is scrolled down, a map, a handle to drag. */
export function takesFinger(element: Element): boolean {
	for (let at: Element | null = element; at && at !== document.body; at = at.parentElement) {
		if (at.scrollTop > 0) return true;
		if (getComputedStyle(at).touchAction === 'none') return true;
	}
	return false;
}

/**
 * Pulling the page down at its very top, to load it again. For an installed app: a browser has its own. The listeners only watch and never
 * hold the browser back, so scrolling stays as quick as it is and an iPhone's page gives as always. They are for touch events, not for
 * pointer events: those end as soon as the browser itself moves the page. Returns what ends it.
 */
export function pullToRefresh(refreshing: Refreshing): () => void {
	let from: { x: number; y: number } | null = null;
	let ours = false;

	function end(go: boolean) {
		const was = ours;
		from = null;
		ours = false;
		if (was) refreshing.release(go);
	}

	let share = 0;
	function start(event: TouchEvent) {
		// A second finger: no pull any more.
		if (event.touches.length !== 1) return end(false);
		const [{ clientX: x, clientY: y }] = event.touches;
		const under = event.target;
		if (scrollY > 0 || !(under instanceof Element) || takesFinger(under)) return;
		if (refreshing.enabled(under)) from = { x, y };
	}
	function move(event: TouchEvent) {
		if (!from) return;
		const [{ clientX, clientY }] = event.touches;
		const way = clientY - from.y;
		if (!ours) {
			const across = Math.abs(clientX - from.x);
			if (Math.max(across, Math.abs(way)) < SLOP) return;
			// Across, up, or the page scrolls after all.
			if (way <= across || scrollY > 0) return end(false);
			ours = true;
		}
		share = Math.max(0, (way - SLOP) / refreshing.far());
		refreshing.move(share);
	}
	const lift = () => end(share >= 1);
	const cancel = () => end(false);

	const passive = { passive: true };
	addEventListener('touchstart', start, passive);
	addEventListener('touchmove', move, passive);
	addEventListener('touchend', lift);
	addEventListener('touchcancel', cancel);
	return () => {
		removeEventListener('touchstart', start);
		removeEventListener('touchmove', move);
		removeEventListener('touchend', lift);
		removeEventListener('touchcancel', cancel);
		end(false);
	};
}
