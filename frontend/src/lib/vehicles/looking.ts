/**
 * The archived vehicle somebody looks at. The app shows the default vehicle everywhere, and an archived one is never that: so
 * this tab remembers it, and the start of the app (+layout.ts) puts it in the place of the default vehicle. The server
 * never hears of it, and the copy of the account on the device does not hold it.
 */
const KEY = 'gefuel.archive-view';

interface Look {
	user: string;
	vehicle: string;
}

/** For a tab that stores nothing. */
let here: Look | null = null;

export function lookAt(user: string, vehicle: string): void {
	here = { user, vehicle };
	try {
		sessionStorage.setItem(KEY, JSON.stringify(here));
	} catch {
		// Then it ends with the next loading of the app.
	}
}

export function lookedAt(user: string): string | null {
	const look = here ?? stored();
	return look?.user === user ? look.vehicle : null;
}

function stored(): Look | null {
	try {
		const look: unknown = JSON.parse(sessionStorage.getItem(KEY) ?? 'null');
		if (typeof look !== 'object' || look === null) return null;
		const { user, vehicle } = look as { user?: unknown; vehicle?: unknown };
		return typeof user === 'string' && typeof vehicle === 'string' ? { user, vehicle } : null;
	} catch {
		return null;
	}
}

export function stopLooking(): void {
	here = null;
	try {
		sessionStorage.removeItem(KEY);
	} catch {
		// Nothing was stored then.
	}
}
