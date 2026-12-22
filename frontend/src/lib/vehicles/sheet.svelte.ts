import { pushState } from '$app/navigation';
import { page } from '$app/state';

/**
 * The vehicle sheet is a history entry of its own (page.state.vehicleSheet), so the phone's back gesture closes it like the
 * close button does. The sheet itself is drawn once, by VehiclePicker in the root layout.
 */
let opener: HTMLElement | null = $state(null);
let closing = false;

export const vehicleSheet = {
	get open(): boolean {
		return page.state.vehicleSheet === true;
	},
	/** The button that opened it gets the focus back; if it is gone (a vehicle was chosen), the vehicle switcher. */
	get opener(): HTMLElement | null {
		return opener?.isConnected ? opener : document.querySelector('header [aria-haspopup="dialog"]');
	},
	show(button: HTMLElement): void {
		opener = button;
		closing = false;
		pushState('', { ...page.state, vehicleSheet: true });
	},
	close(): void {
		// Escape and a tap at the same time must not go back twice.
		if (!vehicleSheet.open || closing) return;
		closing = true;
		history.back();
	},
	/**
	 * Closes the sheet, then runs `next` (a navigation). Not a navigation with replaceState: SvelteKit takes going
	 * back from there for a change of page.state only and would not change the page.
	 */
	closeThen(next: () => void): void {
		if (!vehicleSheet.open) return next();
		addEventListener('popstate', () => setTimeout(next), { once: true });
		vehicleSheet.close();
	}
};
