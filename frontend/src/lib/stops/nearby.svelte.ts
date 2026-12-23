import { page } from '$app/state';
import { canLocate, locate, type LocateProblem } from '#lib/history/position.ts';
import { stationsOf } from '#lib/offline/cache.ts';
import { COMPARED, nearest, type NearStation, type PhonePlace } from './nearby.ts';

/**
 * The location for one form, asked for on a tap. It lives in this object only, so it is gone with the form; what of it
 * goes into the stop, the station field decides, and what goes into the draft, the form for a new stop.
 */
export class Nearby {
	searching = $state(false);
	problem = $state<LocateProblem | null>(null);
	/** Where the phone is, for a name that is typed. */
	place = $state.raw<PhonePlace | null>(null);
	/** The answer to show; null once it was seen or something else was typed. */
	result = $state.raw<{ stations: NearStation[]; failed: boolean } | null>(null);
	/** Counts the searches: an answer to an older one is dropped. */
	#latest = 0;
	#typed = false;
	#open: () => boolean;

	/** `open`: whether the stop may still get a place (not while an earlier send may have arrived). */
	constructor(open: () => boolean) {
		this.#open = open;
	}

	/** Without a location that can be asked for there is nothing to offer. */
	get offered(): boolean {
		return canLocate() && this.#open();
	}

	/** Asks for the location. False: the answer came too late, or there was nothing to ask. */
	async search(vehicle: string): Promise<boolean> {
		if (this.searching || !this.offered) return false;
		const mine = ++this.#latest;
		this.#typed = false;
		this.searching = true;
		this.problem = null;
		this.place = null;
		this.result = null;
		// At the same time, and without the location: the phone compares.
		const loading = stationsOf(page.data.me?.id, vehicle, '', COMPARED).catch(() => null);
		const answer = await locate();
		if (mine !== this.#latest) return false;
		if (typeof answer === 'string') {
			this.searching = false;
			this.problem = answer;
			return true;
		}
		const place = { ...answer, at: Date.now() };
		const stations = await loading;
		if (mine !== this.#latest) return false;
		this.searching = false;
		this.place = place;
		if (!this.#typed) {
			this.result = { stations: nearest(stations ?? [], place), failed: stations === null };
		}
		return true;
	}

	/** A name is being typed: an answer that is still to come must not replace the suggestions for it. */
	typed(): void {
		this.#typed = true;
		this.seen();
	}

	/** The list was closed. */
	seen(): void {
		this.result = null;
		this.problem = null;
	}

	/** A search that is still running has no effect any more. */
	cancel(): void {
		this.#latest += 1;
		this.searching = false;
	}

	/** The location is not needed (any more): nothing of it stays. */
	forget(): void {
		this.cancel();
		this.seen();
		this.place = null;
	}

	/** Another vehicle, with what is typed: its stations are others, and only a place that goes with the name stays. */
	leave(lat: string, lon: string): void {
		this.cancel();
		this.seen();
		if (!this.holds(lat, lon)) this.place = null;
	}

	/** A place from the draft of a stop that was sent; it was found good enough then. */
	restore(place: Omit<PhonePlace, 'accuracy'> | null): void {
		this.forget();
		this.place = place && { ...place, accuracy: 0 };
	}

	/** Whether these coordinates are the phone's (and not a picked station's). */
	holds(lat: string, lon: string): boolean {
		return this.place !== null && this.place.lat === lat && this.place.lon === lon;
	}
}
