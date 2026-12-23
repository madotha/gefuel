import { SvelteMap } from 'svelte/reactivity';
import { api, BATCH_MAX, failureOf, type Failure, type FuelStop } from '#lib/api/client.ts';
import { SELECTION_MAX } from '#lib/export/download.ts';
import type { Filter } from './filter.ts';
import { between } from './selection.ts';

/** Everything that matches a filter, from a stop on, in the largest pages. `onpage` false: stop. */
export async function loadMatching(
	vehicle: string,
	filter: Filter,
	before: string | null,
	onpage: (stops: FuelStop[], total: number) => boolean
): Promise<void> {
	let next = before;
	do {
		const page = await api.fuelStops(vehicle, next, filter, BATCH_MAX);
		if (!onpage(page.stops, page.matching.stop_count)) return;
		next = page.next_cursor ?? null;
	} while (next !== null);
}

/**
 * The stops ticked in the table, as they were then: an action sends exactly the versions the person saw, and the server
 * skips what changed since. It belongs to the rows of `stopHistory`, which ends it with them (another vehicle, another
 * filter, signed out), and outlives everything else: the page, the window's width, an open stop.
 */
class Selection {
	readonly #stops = new SvelteMap<string, FuelStop>();
	/** The last one ticked: a range starts there. */
	#anchor: string | null = null;
	/** Everything that matched was selected on purpose. */
	whole = $state(false);
	/** "Select all that match" is loading. */
	loading = $state.raw<{ count: number; total: number } | null>(null);
	/** Why it did not work. */
	failure = $state.raw<Failure | 'too_many' | null>(null);
	/** Counts the loads: a stopped one adds nothing. */
	#run = 0;

	get size(): number {
		return this.#stops.size;
	}

	has(id: string): boolean {
		return this.#stops.has(id);
	}

	/** In the order they were ticked. */
	get stops(): FuelStop[] {
		return [...this.#stops.values()];
	}

	#add(stops: Iterable<FuelStop>): void {
		for (const stop of stops) {
			if (this.#stops.has(stop.id)) continue;
			if (this.#stops.size >= SELECTION_MAX) {
				this.failure = 'too_many';
				return;
			}
			this.#stops.set(stop.id, stop);
		}
	}

	/** Ticks or unticks a row, with `range` all from the last one to it. */
	toggle(rows: readonly FuelStop[], stop: FuelStop, range: boolean): void {
		this.stop();
		const chosen = range ? between(rows, this.#anchor, stop.id) : [stop];
		if (this.#stops.has(stop.id)) {
			this.whole = false;
			for (const { id } of chosen) this.#stops.delete(id);
		} else this.#add(chosen);
		this.#anchor = stop.id;
	}

	/** The box in the head: all loaded rows, or none at all. */
	toggleLoaded(rows: readonly FuelStop[]): void {
		if (rows.every(({ id }) => this.#stops.has(id))) return this.clear();
		this.stop();
		this.#add(rows);
	}

	/** Selects what matches below the loaded rows, too. */
	async selectAll(
		vehicle: string,
		filter: Filter,
		before: string | null,
		total: number
	): Promise<void> {
		this.stop();
		if (total > SELECTION_MAX) {
			this.failure = 'too_many';
			return;
		}
		const run = this.#run;
		const found: FuelStop[] = [];
		const count = () => this.#stops.size + found.length;
		this.loading = { count: count(), total };
		try {
			await loadMatching(vehicle, filter, before, (stops, now) => {
				if (run !== this.#run) return false;
				found.push(...stops.filter(({ id }) => !this.#stops.has(id)));
				this.loading = { count: count(), total: now };
				return true;
			});
			if (run !== this.#run) return;
			this.#add(found);
			this.whole = this.failure === null;
		} catch (caught) {
			if (run === this.#run) this.failure = failureOf(caught);
		} finally {
			if (run === this.#run) this.loading = null;
		}
	}

	/** Stops loading; what was selected before stays. */
	stop(): void {
		this.#run += 1;
		this.loading = null;
		this.failure = null;
	}

	/** The stop as the person has seen it by now (their own edit, or told that it changed). */
	see(stop: FuelStop): void {
		if (this.#stops.has(stop.id)) this.#stops.set(stop.id, stop);
	}

	drop(ids: Iterable<string>): void {
		for (const id of ids) if (this.#stops.delete(id)) this.whole = false;
	}

	clear(): void {
		this.stop();
		this.#stops.clear();
		this.#anchor = null;
		this.whole = false;
	}
}

export const selection = new Selection();
