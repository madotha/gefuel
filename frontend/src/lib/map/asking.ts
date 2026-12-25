/** What the map remembers on this device. */

/** The live map asks OpenStreetMap: the user has read that and wants it. */
const LIVE = 'gefuel.map-live';

export function liveAgreed(): boolean {
	try {
		return localStorage.getItem(LIVE) === 'yes';
	} catch {
		return false;
	}
}

export function agreeToLive(): void {
	try {
		localStorage.setItem(LIVE, 'yes');
	} catch {
		// It asks again the next time.
	}
}

/**
 * Whether the map asks for the location by itself. Noted before the question and taken back with an answer: refused, or closed
 * without an answer, it does not ask again on this device until "My location" is tapped and works.
 */
const KEY = 'gefuel.map-location';

export function mayAsk(): boolean {
	try {
		return localStorage.getItem(KEY) === null;
	} catch {
		return true;
	}
}

export function setAsking(allowed: boolean): void {
	try {
		if (allowed) localStorage.removeItem(KEY);
		else localStorage.setItem(KEY, 'no');
	} catch {
		// Not stored: it asks the next time.
	}
}

/** Signed out: the next person is asked again. */
export function forgetAnswers(): void {
	try {
		localStorage.removeItem(KEY);
		localStorage.removeItem(LIVE);
	} catch {
		// Nothing was stored then.
	}
}
