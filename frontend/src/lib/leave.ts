/**
 * Forms that stand beside the page on the desktop, where links and other rows stay usable. Whoever wants to take the
 * place of what is open asks here first: each form closes itself, and asks before if something would be lost.
 */

/** Closes the form and runs `next` afterwards; never, when the user stays. */
export type Holder = (next: () => void) => void;

/** The last one lies on top. */
const holders: Holder[] = [];

/** An open form. Returns what takes it out again. */
export function hold(holder: Holder): () => void {
	holders.push(holder);
	return () => {
		const at = holders.lastIndexOf(holder);
		if (at !== -1) holders.splice(at, 1);
	};
}

export const isHeld = (): boolean => holders.length > 0;

/** Closes what is open, from the top down, then runs `next`; at once when nothing is open. */
export function leaveThen(next: () => void): void {
	const open = [...holders];
	const step = (): void => {
		const top = open.pop();
		if (top) top(step);
		else next();
	};
	step();
}
