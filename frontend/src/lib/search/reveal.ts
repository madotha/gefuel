import { topEdge } from '#lib/ui/keyboard.ts';

/** How long an option that comes with an answer of the server is waited for. */
const WAIT_MS = 5000;
/** How long it stays marked, and in its place while the page above it is still growing. */
const MARK_MS = 2500;

const MARK = 'data-found';
const TOUCHES = ['pointerdown', 'wheel', 'keydown', 'touchmove'] as const;

let stop: (() => void) | null = null;

/**
 * Brings the option with this id into view, puts the focus there and marks it for a moment. It may come later than its page. Whoever scrolls,
 * taps or types meanwhile is left alone.
 */
export function reveal(id: string): void {
	stop?.();
	let shown: HTMLElement | null = null;

	// A page on its way out is still there as a picture.
	const look = () =>
		[...document.querySelectorAll<HTMLElement>(`#${CSS.escape(id)}`)].find(
			(element) => element.closest('[inert]') === null
		) ?? null;

	const place = () => {
		if (!shown) return;
		const { top, bottom, height } = shown.getBoundingClientRect();
		const edge = topEdge(shown) + 16;
		// The list beside the sections of "More" scrolls by itself.
		if (getComputedStyle(shown).position === 'fixed' || shown.closest('[data-stays]')) {
			shown.scrollIntoView({ block: 'nearest' });
		} else if (top < edge || bottom > window.innerHeight * 0.8) {
			const room = Math.max(edge, (window.innerHeight - height) / 3);
			window.scrollBy({ top: top - room, behavior: 'instant' });
		}
	};

	const show = (element: HTMLElement) => {
		shown = element;
		place();
		const heading = element.querySelector<HTMLElement>('h2, h3');
		const target = heading ?? element;
		target.tabIndex = -1;
		target.focus({ preventScroll: true });
		element.setAttribute(MARK, '');
		clearTimeout(timer);
		timer = setTimeout(end, MARK_MS);
		grows.observe(document.body);
	};

	const changes = new MutationObserver(() => {
		const element = shown ? null : look();
		if (element) show(element);
	});
	const grows = new ResizeObserver(place);
	let timer = setTimeout(end, WAIT_MS);

	function end() {
		clearTimeout(timer);
		changes.disconnect();
		grows.disconnect();
		for (const touch of TOUCHES) removeEventListener(touch, end, true);
		shown?.removeAttribute(MARK);
		stop = null;
	}
	stop = end;
	for (const touch of TOUCHES) addEventListener(touch, end, { capture: true, passive: true });

	const there = look();
	if (there) show(there);
	else changes.observe(document.body, { childList: true, subtree: true });
}
