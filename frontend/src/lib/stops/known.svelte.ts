import { api, type FuelStop } from '#lib/api/client.ts';
import { outbox } from '#lib/offline/outbox.svelte.ts';
import { timelineOf, waitingStops } from '#lib/offline/provisional.ts';
import type { Known } from './consumption.ts';
import type { KnownTrips } from './trips.ts';

/**
 * The stops around the one in the form, for its consumption while typing: from the server, never from the copy on this
 * device, where stops of other people may be missing. Without an answer there is none.
 */
export class KnownStops {
	#answer = $state.raw<{
		vehicle: string;
		stops: FuelStop[];
		until: string | null;
		complete: boolean;
	} | null>(null);

	/** `edited`: a stored stop, whose neighbours may be older than the newest page. Returns what gives the answer up. */
	load(vehicle: string, edited: { id: string; until: string } | null): () => void {
		let current = true;
		this.#answer = null;
		api.fuelStops(vehicle, edited?.id ?? null).then(
			({ stops, next_cursor }) => {
				if (!current) return;
				const complete = next_cursor == null;
				this.#answer = { vehicle, stops, until: edited?.until ?? null, complete };
			},
			// The consumption is an extra: the form works without it.
			() => undefined
		);
		return () => (current = false);
	}

	/** With the stops that wait on this device; null: not known (yet). */
	of(vehicle: string): (Known & KnownTrips) | null {
		const answer = this.#answer;
		if (answer?.vehicle !== vehicle) return null;
		const waiting = waitingStops(
			outbox.entries.filter((entry) => entry.vehicle === vehicle),
			null
		).filter(({ stop }) => !answer.stops.some(({ id }) => id === stop.id));
		const logged = [
			...answer.stops,
			...waiting.filter(({ entry }) => entry.state === 'waiting').map(({ stop }) => stop)
		];
		return {
			logged,
			stops: logged.map(timelineOf),
			until: answer.until,
			complete: answer.complete,
			unsure: waiting
				.filter(({ entry }) => entry.state === 'refused')
				.map(({ stop }) => stop.occurred_at)
		};
	}
}
