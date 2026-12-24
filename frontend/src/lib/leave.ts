/**
 * Forms that stand beside the page on the desktop, where links and other rows stay usable. Whoever wants to take the
 * place of what is open asks here first: each form closes itself, and asks before if something would be lost.
 */

/** Closes the form and runs `next` afterwards; never, when the user stays. */
export type Holder = (next: () => void) => void;

interface Held {
	close: Holder;
	leadsBack?: (link: Element) => boolean;
}

/** The last one lies on top. */
const holders: Held[] = [];

/**
 * An open form. Returns what takes it out again. `leadsBack`: a link in the form that it does not close for, because "Back" leads to
 * the form again, with what was typed.
 */
export function hold(close: Holder, leadsBack?: Held['leadsBack']): () => void {
	const held = { close, leadsBack };
	holders.push(held);
	return () => {
		const at = holders.lastIndexOf(held);
		if (at !== -1) holders.splice(at, 1);
	};
}

export const isHeld = (): boolean => holders.length > 0;

/** The link may be followed while the form on top stays open in the history. */
export const leadsBack = (link: Element): boolean => holders.at(-1)?.leadsBack?.(link) === true;

/** Closes what is open, from the top down, then runs `next`; at once when nothing is open. */
export function leaveThen(next: () => void): void {
	const open = [...holders];
	const step = (): void => {
		const top = open.pop();
		if (top) top.close(step);
		else next();
	};
	step();
}
