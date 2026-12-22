/** The short message at the bottom of the app, e.g. after saving. One at a time: a new one replaces the last. */
export interface ToastMessage {
	text: string;
	/** One button, e.g. "Undo"; tapping it closes the message. */
	action?: { label: string; run: () => void | Promise<void> };
	/** How long it stays, not counting the time it is hovered or focused. Default: 6 s. */
	ms?: number;
}

let current = $state.raw<ToastMessage | null>(null);

export const toast = {
	get current(): ToastMessage | null {
		return current;
	},
	/** Survives a navigation: call it before or after going to another page. */
	show(message: ToastMessage): void {
		current = message;
	},
	/** With `message` only if that one is still shown. */
	dismiss(message?: ToastMessage): void {
		if (message === undefined || message === current) current = null;
	}
};
