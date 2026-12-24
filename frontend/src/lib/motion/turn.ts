import { halt, move } from './move.ts';
import { amount, feel } from './values.ts';

/**
 * From one page to the next. Only the new page moves: it is there at once, for the eyes, the finger and the keyboard, and
 * settles into its place, a short way and out of a fade. The old one is simply gone, so there is no picture of it to take, to
 * keep in memory or to tap by mistake, and the change never waits.
 *
 * The app says what is what (`leaving`): which page lies deeper, and which are beside each other. The parts of the page that
 * change are marked `data-page`; one may stand inside another (a page with a navigation of its own, whose content changes).
 * Everything around them, the frame, stands still.
 */

/** Deeper: from the right. Back up: from the left. Beside it: it only fades. */
export type Way = 'in' | 'out' | 'across';

/** A back or forward step this soon (ms) after a click was the click's doing. */
const CLICKED = 300;

/**
 * Has the browser shown the change itself (a swipe from the edge)? Then ours would be a second one. A browser that doesn't
 * say so (Safari before 18): only a step that a click just asked for was surely none.
 */
export function shownByBrowser(event: PopStateEvent, sinceClick: number): boolean {
	const { hasUAVisualTransition } = event as { hasUAVisualTransition?: boolean };
	return hasUAVisualTransition ?? sinceClick > CLICKED;
}

export function turnFrames(way: Way, from: number): Keyframe[] {
	// Fading only: no `transform` at all, which would take what is fixed to the window along.
	if (way === 'across') return [{ opacity: from }, { opacity: 1 }];
	const side = way === 'in' ? 1 : -1;
	return [
		{ transform: `translateX(calc(${side} * var(--motion-page-way)))`, opacity: from },
		// Not `none`: what is fixed inside keeps to the page until the movement is taken away, and does not jump before.
		{ transform: 'translateX(0)', opacity: 1 }
	];
}

const pages = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('[data-page]')];

/** For each page on its way: no longer follow the window. */
const held = new Map<HTMLElement, () => void>();

/**
 * A `transform` takes along what is fixed to the window: it then lies in the page, which may be scrolled. `--page-scrolled`
 * tells it how far (`top: var(--page-scrolled, 0px)`), only while the page moves.
 */
function hold(page: HTMLElement): void {
	const follow = () =>
		page.style.setProperty('--page-scrolled', `${-page.getBoundingClientRect().top}px`);
	follow();
	addEventListener('scroll', follow, { passive: true });
	held.set(page, () => {
		removeEventListener('scroll', follow);
		page.style.removeProperty('--page-scrolled');
	});
}

function release(page: HTMLElement): void {
	held.get(page)?.();
	held.delete(page);
}

/** What is moving now stands in its place at once: something is about to be fixed to the window, or measured. */
export function settlePages(): void {
	for (const page of pages()) {
		halt(page);
		release(page);
		page.parentElement?.removeAttribute('data-turning');
	}
}

async function turn(page: HTMLElement, way: Way): Promise<void> {
	const box = page.parentElement;
	// On its way from the right it would make the window wider: the styles cut it off while this is there.
	box?.toggleAttribute('data-turning', way === 'in');
	const how = feel(`page-${way}`);
	if (how && way !== 'across') hold(page);
	const ended = await move(page, turnFrames(way, amount('page-from')), how);
	if (!ended) return;
	release(page);
	box?.removeAttribute('data-turning');
}

export interface Turning {
	/**
	 * Another page is ready and about to take the place of this one. Null: without a movement. `popped`: the event of a step
	 * back or forward. Don't call it when the page stays (another query, a hash, a sheet's entry in the history).
	 */
	leaving: (way: Way | null, popped?: PopStateEvent) => void;
	/** It has taken the place, and is scrolled to where it belongs. Call it before the browser draws. */
	arrived: () => void;
	stop: () => void;
}

export function turning(): Turning {
	let next: { way: Way | null; before: HTMLElement[] } | null = null;
	/** Something was tapped since the last change. */
	let asked = false;
	let clickedAt = -Infinity;

	const acted = () => {
		asked = true;
		clickedAt = performance.now();
	};
	addEventListener('click', acted, { capture: true, passive: true });
	addEventListener('submit', acted, { capture: true, passive: true });

	return {
		leaving(way, popped) {
			// Nobody asked: the page only led on to the right one. What moves already goes on, nothing starts anew.
			next = null;
			if (!asked && !popped) return;
			const shown = popped && shownByBrowser(popped, performance.now() - clickedAt);
			next = { way: shown || document.hidden ? null : way, before: pages() };
		},
		arrived() {
			if (!next) return;
			const { way, before } = next;
			next = null;
			asked = false;
			settlePages();
			// The innermost part that has stayed: what stands around it (a navigation of its own) hasn't changed.
			const page = pages()
				.filter((one) => before.includes(one))
				.at(-1);
			if (page && way) void turn(page, way);
		},
		stop() {
			settlePages();
			removeEventListener('click', acted, { capture: true });
			removeEventListener('submit', acted, { capture: true });
		}
	};
}
