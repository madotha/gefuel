import { feel, amount, move, moving } from '#lib/motion/index.ts';

/** A sheet stood beside the page the last time somebody looked. */
let taken = false;
let planned = false;

/**
 * A sheet beside the page has come or gone, and the page (`--sheet-room` in app.css) has its new width at once: a table that is
 * laid out anew for every frame would stutter. What stands on the page goes on from its old place, and what got another width fades in.
 * Looked at once before the next frame, so one sheet in place of another moves nothing.
 */
export function roomChanged(): void {
	if (planned) return;
	planned = true;
	requestAnimationFrame(() => {
		planned = false;
		const now = document.querySelector('dialog.beside[open]') !== null;
		if (now === taken) return;
		taken = now;
		const settle = feel(now ? 'in' : 'out');
		const page = document.querySelector<HTMLElement>('.with-nav .sections, .with-nav .page');
		if (!settle || !page) return;
		// Another page has come with it: that one was never at the old place.
		if ([...document.querySelectorAll('[data-page]')].some(moving)) return;

		const parts = partsOf(page);
		const root = document.documentElement.style;
		root.setProperty('--sheet-room', now ? '0px' : 'var(--sheet-width)');
		const before = parts.map((part) => part.getBoundingClientRect());
		root.removeProperty('--sheet-room');
		const after = parts.map((part) => part.getBoundingClientRect());

		parts.forEach((part, at) => {
			const [old, box] = [before[at], after[at]];
			if (!old || !box || box.width === 0 || box.top > innerHeight || box.bottom < 0) return;
			const resized = Math.abs(old.width - box.width) > 1;
			if (!resized && Math.abs(old.left - box.left) < 1) return;
			const from = {
				transform: `translateX(${old.left - box.left}px)`,
				opacity: resized ? amount('room-fade') : 1
			};
			void move(part, [from, { transform: 'none', opacity: 1 }], settle);
		});
	});
}

/** A moving element would take a sheet or a bar inside it along: only what holds none. */
function partsOf(element: HTMLElement): HTMLElement[] {
	return [...element.children].flatMap((child) => {
		if (!(child instanceof HTMLElement) || child instanceof HTMLDialogElement) return [];
		if (getComputedStyle(child).position === 'fixed') return [];
		const holds =
			child.matches('.page, [data-page]') || child.querySelector('dialog[open]') !== null;
		return holds ? partsOf(child) : [child];
	});
}
