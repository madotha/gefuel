import type { IconName } from '#lib/ui/icons.ts';

/** The short message at the bottom of the app, e.g. after saving. One at a time: a new one replaces the last. */
export interface ToastMessage {
	text: string;
	/** One button, e.g. "Undo"; tapping it closes the message. */
	action?: { label: string; run: () => void | Promise<void> };
	/** How long it stays, not counting the time it is hovered or focused. Default: 6 s. */
	ms?: number;
}

/** One outcome of an action on several things. */
export interface ReportLine {
	icon: IconName;
	title: string;
	text: string;
	/** Closes the report. */
	action?: { icon?: IconName; label: string; run: () => void | Promise<void> };
}

/** What did not work as a whole: it stays until it is closed, and a short message does not replace it. */
export interface Report {
	title: string;
	lines: ReportLine[];
	/** Its button had the focus: where does it go? */
	onclosed?: () => void;
}

let current = $state.raw<ToastMessage | null>(null);
let report = $state.raw<Report | null>(null);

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
	},
	get report(): Report | null {
		return report;
	},
	/** Null closes it. */
	set report(next: Report | null) {
		report = next;
	}
};
