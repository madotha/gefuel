import { SvelteMap } from 'svelte/reactivity';
import { api, BATCH_MAX, failureOf, type Failure, type HistoryKind } from '#lib/api/client.ts';
import { SELECTION_MAX } from '#lib/export/download.ts';
import { countOf, entriesOf, type Entry } from './entry.ts';
import type { Filter } from './filter.ts';
import { between } from './selection.ts';

/** Everything of these kinds that matches a filter, from a cursor on, in the largest pages. `onpage` false: stop. */
export async function loadMatching(
	vehicle: string,
	kind: HistoryKind,
	filter: Filter,
	before: string | null,
	onpage: (entries: Entry[], total: number) => boolean
): Promise<void> {
	let next = before;
	do {
		const page = await api.history(vehicle, kind, next, filter, BATCH_MAX);
		if (!onpage(entriesOf(page), countOf(page.matching))) return;
		next = page.next_cursor ?? null;
	} while (next !== null);
}

/**
 * The stops and costs ticked in the table, as they were then: an action sends exactly the versions the person saw, and the server
 * skips what changed since. It belongs to the rows of `stopHistory`, which ends it with them (another vehicle, another
 * filter, signed out), and outlives everything else: the page, the window's width, an open entry.
 */
class Selection {
	readonly #entries = new SvelteMap<string, Entry>();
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
		return this.#entries.size;
	}

	has(id: string): boolean {
		return this.#entries.has(id);
	}

	/** In the order they were ticked. */
	get entries(): Entry[] {
		return [...this.#entries.values()];
	}

	#add(entries: Iterable<Entry>): void {
		for (const entry of entries) {
			if (this.#entries.has(entry.id)) continue;
			if (this.#entries.size >= SELECTION_MAX) {
				this.failure = 'too_many';
				return;
			}
			this.#entries.set(entry.id, entry);
		}
	}

	/** Ticks or unticks a row, with `range` all from the last one to it. */
	toggle(rows: readonly Entry[], entry: Entry, range: boolean): void {
		this.stop();
		const chosen = range ? between(rows, this.#anchor, entry.id) : [entry];
		if (this.#entries.has(entry.id)) {
			this.whole = false;
			for (const { id } of chosen) this.#entries.delete(id);
		} else this.#add(chosen);
		this.#anchor = entry.id;
	}

	/** The box in the head: all loaded rows, or none at all. */
	toggleLoaded(rows: readonly Entry[]): void {
		if (rows.every(({ id }) => this.#entries.has(id))) return this.clear();
		this.stop();
		this.#add(rows);
	}

	/** Selects what matches below the loaded rows, too. */
	async selectAll(
		vehicle: string,
		kind: HistoryKind,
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
		const found: Entry[] = [];
		const count = () => this.#entries.size + found.length;
		this.loading = { count: count(), total };
		try {
			await loadMatching(vehicle, kind, filter, before, (entries, now) => {
				if (run !== this.#run) return false;
				found.push(...entries.filter(({ id }) => !this.#entries.has(id)));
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

	/** The entry as the person has seen it by now (their own edit, or told that it changed). */
	see(entry: Entry): void {
		if (this.#entries.has(entry.id)) this.#entries.set(entry.id, entry);
	}

	drop(ids: Iterable<string>): void {
		for (const id of ids) if (this.#entries.delete(id)) this.whole = false;
	}

	clear(): void {
		this.stop();
		this.#entries.clear();
		this.#anchor = null;
		this.whole = false;
	}
}

export const selection = new Selection();
