import { pushState } from '$app/navigation';
import { page } from '$app/state';

/**
 * The car sheet is a history entry of its own (page.state.carSheet), so the phone's back gesture closes it like the
 * close button does. The sheet itself is drawn once, by CarPicker in the root layout.
 */
let opener: HTMLElement | null = $state(null);
let closing = false;

export const carSheet = {
	get open(): boolean {
		return page.state.carSheet === true;
	},
	/** The button that opened it gets the focus back; if it is gone (a car was chosen), the car switcher. */
	get opener(): HTMLElement | null {
		return opener?.isConnected ? opener : document.querySelector('header [aria-haspopup="dialog"]');
	},
	show(button: HTMLElement): void {
		opener = button;
		closing = false;
		pushState('', { ...page.state, carSheet: true });
	},
	close(): void {
		// Escape and a tap at the same time must not go back twice.
		if (!carSheet.open || closing) return;
		closing = true;
		history.back();
	},
	/**
	 * Closes the sheet, then runs `next` (a navigation). Not a navigation with replaceState: SvelteKit takes going
	 * back from there for a change of page.state only and would not change the page.
	 */
	closeThen(next: () => void): void {
		if (!carSheet.open) return next();
		addEventListener('popstate', () => setTimeout(next), { once: true });
		carSheet.close();
	}
};
