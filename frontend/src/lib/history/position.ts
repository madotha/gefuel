import { m } from '#lib/paraglide/messages.js';
import type { Position } from './edit.ts';

/** Six decimals are about 10 cm, more than any phone knows, and what the server takes. */
export function positionOf({ latitude, longitude }: GeolocationCoordinates): Position {
	const text = (degrees: number) =>
		degrees
			.toFixed(6)
			.replace(/\.?0+$/, '')
			.replace(/^-0$/, '0');
	return { lat: text(latitude), lon: text(longitude) };
}

/** Where the device is, and how exactly it knows (metres). */
export interface Located extends Position {
	accuracy: number;
}

export type LocateProblem = 'denied' | 'unavailable' | 'timeout';

/** Whether the browser can be asked at all: it answers only on a secure page (https or localhost). */
export const canLocate = (): boolean => window.isSecureContext && 'geolocation' in navigator;

/** Asks the browser once, which asks the user. Call it only on a tap. */
export function locate(): Promise<Located | LocateProblem> {
	return new Promise((done) => {
		if (!navigator.geolocation) {
			done('unavailable');
			return;
		}
		navigator.geolocation.getCurrentPosition(
			({ coords }) => done({ ...positionOf(coords), accuracy: coords.accuracy }),
			({ code, PERMISSION_DENIED, TIMEOUT }) =>
				done(code === PERMISSION_DENIED ? 'denied' : code === TIMEOUT ? 'timeout' : 'unavailable'),
			{ enableHighAccuracy: true, timeout: 15_000, maximumAge: 0 }
		);
	});
}

/** Why there is no location, in words. */
export function problemText(problem: LocateProblem): string {
	if (problem === 'denied') return m.location_denied();
	return problem === 'timeout' ? m.location_timeout() : m.location_unavailable();
}
