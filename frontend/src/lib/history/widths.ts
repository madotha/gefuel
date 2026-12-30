import { WIDEST, type Widths } from './columns.ts';

/** The widths of the table's columns, on this device: they depend on the screen. Px at normal text size, only what was changed. */
const KEY = 'gefuel-columns';

/** What is stored, without anything that is no width; a column this app does not know does no harm. */
export function parseWidths(stored: string | null): Widths {
	try {
		const all: unknown = JSON.parse(stored ?? '{}');
		if (typeof all !== 'object' || all === null) return {};
		return Object.fromEntries(
			Object.entries(all).filter(([, px]) => typeof px === 'number' && px > 0 && px <= WIDEST)
		);
	} catch {
		return {};
	}
}

export function readWidths(): Widths {
	try {
		return parseWidths(localStorage.getItem(KEY));
	} catch {
		return {};
	}
}

export function writeWidths(widths: Widths): void {
	try {
		if (Object.keys(widths).length === 0) localStorage.removeItem(KEY);
		else localStorage.setItem(KEY, JSON.stringify(widths));
	} catch {
		// Not allowed here: they count until the page is closed.
	}
}
