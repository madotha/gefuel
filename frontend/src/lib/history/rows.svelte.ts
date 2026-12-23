import type { FuelStop } from '#lib/api/client.ts';
import { outbox } from '#lib/offline/outbox.svelte.ts';
import { mergeStops, waitingStops, type WaitingStop } from '#lib/offline/provisional.ts';
import { matches } from './filter.ts';
import { stopHistory } from './history.svelte.ts';
import { stopStatus } from './stops.ts';
import { m } from '#lib/paraglide/messages.js';

/** The history as the screens show it: the loaded stops, and among them those that wait on this device. */
class Rows {
	readonly #all = $derived(
		waitingStops(
			outbox.entries.filter((entry) => entry.vehicle === stopHistory.vehicle),
			// Among the stops a filter leaves, the way back to the last full tank has holes.
			stopHistory.stops && !(stopHistory.active && stopHistory.filtered)
				? { stops: stopHistory.stops, more: stopHistory.next !== null }
				: null
		)
	);
	/** Those that match, newest first. */
	readonly waiting = $derived(
		stopHistory.active && stopHistory.filtered
			? this.#all.filter(({ stop }) => matches(stop, stopHistory.filter))
			: this.#all
	);
	/** Newest first; null: nothing is known yet. */
	readonly stops = $derived(
		stopHistory.stops === null && this.waiting.length === 0
			? null
			: mergeStops(stopHistory.stops ?? [], this.waiting)
	);

	waitingOf(stop: FuelStop): WaitingStop | null {
		return this.waiting.find((other) => other.stop === stop) ?? null;
	}

	/** The pill of a row: the consumption or why there is none, or that the stop is not on the server yet. */
	statusOf(stop: FuelStop): {
		kind: 'value' | 'partial' | 'pending' | 'attention';
		text: string;
	} {
		const waiting = this.waitingOf(stop);
		if (waiting === null) return stopStatus(stop);
		return waiting.entry.state === 'refused'
			? { kind: 'attention', text: m.waiting_attention() }
			: { kind: 'pending', text: m.waiting_status() };
	}
}

export const rows = new Rows();
