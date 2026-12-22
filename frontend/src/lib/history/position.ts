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

/** Asks the browser once, which asks the user. Call it only on a tap. */
export function locate(): Promise<Position | 'denied' | 'unavailable'> {
	return new Promise((done) => {
		if (!navigator.geolocation) {
			done('unavailable');
			return;
		}
		navigator.geolocation.getCurrentPosition(
			({ coords }) => done(positionOf(coords)),
			({ code, PERMISSION_DENIED }) => done(code === PERMISSION_DENIED ? 'denied' : 'unavailable'),
			{ enableHighAccuracy: true, timeout: 15_000, maximumAge: 0 }
		);
	});
}
