/** How the sidebar stands on this device: its width, and whether it is folded to the rail of icons. Px at normal text size. */
export interface SidebarChoice {
	/** Left out: 17rem. */
	width?: number;
	/** Left out: the window decides. */
	folded?: boolean;
}

export const RAIL = 84;
export const STANDARD = 272;
export const NARROWEST = 200;
export const WIDEST = 480;
/** What the page keeps beside it. */
export const PAGE = 650;

const KEY = 'gefuel-sidebar';

export function parseSidebar(stored: string | null): SidebarChoice {
	try {
		const all: unknown = JSON.parse(stored ?? '{}');
		if (typeof all !== 'object' || all === null) return {};
		const { width, folded } = all as Record<string, unknown>;
		return {
			...(typeof width === 'number' && width >= NARROWEST && width <= WIDEST ? { width } : {}),
			...(typeof folded === 'boolean' ? { folded } : {})
		};
	} catch {
		return {};
	}
}

/** The most it takes in a window of this width. */
export const mostOf = (room: number): number =>
	Math.max(NARROWEST, Math.min(WIDEST, Math.floor(room - PAGE)));

/**
 * The edge was moved to `px`. Far enough to the left it folds, and from the rail it opens; a key opens it at once. What the window would
 * do by itself is not kept as a choice, so a wide and a narrow window go on having their own.
 */
export function movedTo(
	choice: SidebarChoice,
	px: number,
	now: { folded: boolean; byWindow: boolean; done: boolean },
	/** As it was when the edge was taken hold of: folded, it keeps that width for the next time. */
	start: SidebarChoice = choice
): SidebarChoice {
	const folds = now.folded && now.done ? px <= RAIL : px < (RAIL + NARROWEST) / 2;
	if (folds) return fold(start, true, now.byWindow);
	return { ...fold(choice, false, now.byWindow), width: Math.max(NARROWEST, px) };
}

export function fold(choice: SidebarChoice, folded: boolean, byWindow: boolean): SidebarChoice {
	const { width } = choice;
	return { ...(width === undefined ? {} : { width }), ...(folded === byWindow ? {} : { folded }) };
}

export function readSidebar(): SidebarChoice {
	try {
		return parseSidebar(localStorage.getItem(KEY));
	} catch {
		return {};
	}
}

export function writeSidebar(choice: SidebarChoice): void {
	try {
		if (Object.keys(choice).length === 0) localStorage.removeItem(KEY);
		else localStorage.setItem(KEY, JSON.stringify(choice));
	} catch {
		// Not allowed here: it counts until the page is closed.
	}
}
