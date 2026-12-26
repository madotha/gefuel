/** The line that says that other costs can be logged too, for whoever only logs fuel. Hidden once, it stays hidden on this device. */
const keyOf = (user: string) => `gefuel.costs-mention.${user}`;

export function isHidden(user: string): boolean {
	try {
		return localStorage.getItem(keyOf(user)) !== null;
	} catch {
		return false;
	}
}

export function hide(user: string): void {
	try {
		localStorage.setItem(keyOf(user), 'hidden');
	} catch {
		// It is back when the app is opened the next time.
	}
}
