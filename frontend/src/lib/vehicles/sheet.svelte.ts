import { pushState } from '$app/navigation';
import { page } from '$app/state';

/**
 * A sheet that is a history entry of its own (a flag in page.state), so the phone's back gesture closes it like the
 * close button does.
 */
function historySheet(key: 'vehicleSheet' | 'vehicleKinds', fallback?: () => HTMLElement | null) {
	let opener: HTMLElement | null = $state(null);
	let closing = false;

	return {
		get open(): boolean {
			return page.state[key] === true;
		},
		/** The button that opened it gets the focus back. */
		get opener(): HTMLElement | null {
			return opener?.isConnected ? opener : (fallback?.() ?? null);
		},
		show(button: HTMLElement): void {
			opener = button;
			closing = false;
			pushState('', { ...page.state, [key]: true });
		},
		close(): void {
			// Escape and a tap at the same time, or two quick taps, must not go back twice.
			if (page.state[key] !== true || closing) return;
			closing = true;
			history.back();
		},
		/**
		 * Closes the sheet, then runs `next` (a navigation). Not a navigation with replaceState: SvelteKit takes going
		 * back from there for a change of page.state only and would not change the page.
		 */
		closeThen(next: () => void): void {
			if (page.state[key] !== true) return next();
			addEventListener('popstate', () => setTimeout(next), { once: true });
			this.close();
		}
	};
}

/**
 * The user's vehicles, drawn once by VehiclePicker in the root layout. If the button that opened it is gone (a vehicle
 * was chosen), the focus goes to the vehicle switcher, that of an open form first, on the desktop to the chosen vehicle in the
 * sidebar.
 */
export const vehicleSheet = historySheet(
	'vehicleSheet',
	() =>
		document.querySelector<HTMLElement>('nav button[aria-pressed="true"][data-tip]') ??
		document.querySelector<HTMLElement>('dialog.tall[open] [aria-haspopup="dialog"]') ??
		document.querySelector<HTMLElement>('header [aria-haspopup="dialog"]')
);

/** The kinds of vehicles, in the form for a vehicle (KindSheet). */
export const kindSheet = historySheet('vehicleKinds');
