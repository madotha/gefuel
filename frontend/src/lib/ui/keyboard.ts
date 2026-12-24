/** What of the window the on-screen keyboard covers. */
export interface Viewport {
	/** Height of the page's area; iOS and Android leave it as it is when the keyboard opens. */
	layoutHeight: number;
	/** The part that is really visible (window.visualViewport). */
	visualHeight: number;
	offsetTop: number;
	scale: number;
}

/** Smaller differences are the browser's own bars, not a keyboard. */
const KEYBOARD_MINIMUM = 80;

/** How far up something at the bottom of the window has to move to stand on the keyboard; 0 without one. */
export function keyboardInset({ layoutHeight, visualHeight, offsetTop, scale }: Viewport): number {
	// Zoomed in, a small visible part says nothing about a keyboard.
	if (Math.abs(scale - 1) > 0.01) return 0;
	if (layoutHeight - visualHeight < KEYBOARD_MINIMUM) return 0;
	return Math.max(0, Math.round(layoutHeight - visualHeight - offsetTop));
}

/** Whether the keyboard is open at all, however far the page is moved. */
export const keyboardOpen = ({ layoutHeight, visualHeight, scale }: Viewport): boolean =>
	Math.abs(scale - 1) <= 0.01 && layoutHeight - visualHeight >= KEYBOARD_MINIMUM;

export function currentViewport(): Viewport {
	const visual = window.visualViewport;
	const layoutHeight = document.documentElement.clientHeight;
	return {
		layoutHeight,
		visualHeight: visual?.height ?? layoutHeight,
		offsetTop: visual?.offsetTop ?? 0,
		scale: visual?.scale ?? 1
	};
}

/** Above this line the bar at the top covers what scrolls: the page's, or that of the sheet `element` is in. */
export function topEdge(element: Element): number {
	const sheet = element.closest('dialog');
	const free = getComputedStyle(sheet ?? document.documentElement).scrollPaddingTop;
	return (sheet ? sheet.getBoundingClientRect().top + 8 : 0) + (parseFloat(free) || 0);
}

/**
 * For a tap that leads to a form with a focused number field. iOS opens the keyboard only for a focus inside the tap
 * itself, and keeps it open when the focus moves on: an invisible field takes it until the form is there.
 */
export function holdKeyboard(): void {
	if (!matchMedia('(pointer: coarse)').matches) return;
	const field = document.createElement('input');
	field.inputMode = 'decimal';
	field.tabIndex = -1;
	field.setAttribute('aria-hidden', 'true');
	field.className = 'keyboard-holder';
	document.body.append(field);
	field.focus({ preventScroll: true });
	field.addEventListener('blur', () => setTimeout(() => field.remove()), { once: true });
	setTimeout(() => field.remove(), 1500);
}
