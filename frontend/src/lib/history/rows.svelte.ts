import { outbox } from '#lib/offline/outbox.svelte.ts';
import { mergeStops, waitingStops, type WaitingStop } from '#lib/offline/provisional.ts';
import { matches } from './filter.ts';
import { stopHistory } from './history.svelte.ts';
import { categoryName } from '#lib/costs/categories.ts';
import { isCost, stopsOf, type Entry } from './entry.ts';
import { stopStatus } from './stops.ts';
import { m } from '#lib/paraglide/messages.js';

/** The history as the screens show it: the loaded entries, and among them those that wait on this device. */
class Rows {
	readonly #all = $derived(
		waitingStops(
			outbox.entries.filter((entry) => entry.vehicle === stopHistory.vehicle),
			// Among the stops a filter leaves, the way back to the last full tank has holes.
			stopHistory.entries &&
				stopHistory.kind !== 'costs' &&
				!(stopHistory.active && stopHistory.filtered)
				? { stops: stopsOf(stopHistory.entries), more: stopHistory.next !== null }
				: null
		)
	);
	/** Those that match, newest first. */
	readonly waiting = $derived.by(() => {
		if (!stopHistory.filtered) return this.#all;
		if (stopHistory.kind === 'costs') return [];
		return stopHistory.active
			? this.#all.filter(({ stop }) => matches(stop, stopHistory.filter, stopHistory.station))
			: this.#all;
	});
	/** Newest first; null: nothing is known yet. */
	readonly entries = $derived<Entry[] | null>(
		stopHistory.entries === null && this.waiting.length === 0
			? null
			: mergeStops(stopHistory.entries ?? [], this.waiting)
	);

	waitingOf(stop: Entry): WaitingStop | null {
		return this.waiting.find((other) => other.stop === stop) ?? null;
	}

	/** The pill of a row: the kind of a cost; for a stop the consumption or why there is none, or that the stop is not on the server yet. */
	statusOf(stop: Entry): {
		kind: 'value' | 'partial' | 'pending' | 'attention';
		text: string;
	} {
		if (isCost(stop)) return { kind: 'partial', text: categoryName(stop.category) };
		const waiting = this.waitingOf(stop);
		if (waiting === null) return stopStatus(stop);
		return waiting.entry.state === 'refused'
			? { kind: 'attention', text: m.waiting_attention() }
			: { kind: 'pending', text: m.waiting_status() };
	}
}

export const rows = new Rows();
