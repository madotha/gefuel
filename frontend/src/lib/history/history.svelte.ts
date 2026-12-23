import { selection } from './selection.svelte.ts';
import { saveStops, savedStops, unreachable } from '#lib/offline/cache.ts';
import {
	api,
	BATCH_MAX,
	failureOf,
	type Failure,
	type FuelStop,
	type Matching,
	type MonthTotal
} from '#lib/api/client.ts';
import { isFiltered, NO_FILTER, searchOf, type Filter } from './filter.ts';

/** Stops of the first page, which stay when the history is opened anew. */
const FIRST = 50;

/**
 * The loaded part of a vehicle's history. It outlives the page, so coming back from a stop finds the same rows at
 * once and the browser can restore the scroll position; the rows are then loaded again in the background. In memory
 * only, for one account and vehicle at a time. The filter lives here too, above the phone's cards and the desktop's
 * table, so a window that changes its width keeps it. What is ticked in the table (`selection`) ends with these rows.
 */
class History {
	/** The vehicle the rows belong to. */
	vehicle = $state<string | null>(null);
	/** Newest first; null: nothing loaded yet. */
	stops = $state.raw<FuelStop[] | null>(null);
	months = $state.raw<MonthTotal[]>([]);
	/** Where the next page starts; null: everything is loaded. */
	next = $state<string | null>(null);
	/** Which stops are asked for. */
	filter = $state.raw<Filter>(NO_FILTER);
	/** The rows are those of the filter. False: there is no connection to search with, and they are the newest ones. */
	filtered = $state(true);
	/** Number, litres and money of everything that matches; null: not known (a copy on this device). */
	matching = $state.raw<Matching | null>(null);
	/** Every year with stops, newest first, whatever the filter says. */
	years = $state.raw<number[]>([]);
	loading = $state(false);
	failure = $state.raw<Failure | null>(null);
	#account: string | null = null;
	/** Counts the loads: an answer that a later load overtook is dropped. */
	#run = 0;
	/** So many stops a load brings back, as far as there are any: what was shown when it started. */
	#count = 0;
	/** The filter the rows were loaded with, as in the address. */
	#shown = '';

	/** Shows a vehicle's history: what is there already, and the current state as soon as it arrives. */
	open(account: string, vehicle: string): Promise<void> {
		if (this.#account !== account || this.vehicle !== vehicle) {
			// The filter is what the page asks for, not something of the vehicle before.
			const { filter } = this;
			this.clear();
			this.filter = filter;
			this.#account = account;
			this.vehicle = vehicle;
		}
		return this.refresh();
	}

	/** Forgets everything (another account or vehicle, signed out). */
	clear(): void {
		this.#run += 1;
		selection.clear();
		this.#account = this.vehicle = this.stops = this.next = this.failure = null;
		this.months = [];
		this.years = [];
		this.matching = null;
		this.filter = NO_FILTER;
		this.filtered = true;
		this.#shown = '';
		this.loading = false;
	}

	/** Back to the first page, when the history is opened from the top. */
	shorten(): void {
		// Also for a load that is on its way: it would bring the other pages back.
		this.#count = 0;
		if (this.stops === null || this.stops.length <= FIRST) return;
		this.stops = this.stops.slice(0, FIRST);
		this.next = this.stops[FIRST - 1].id;
	}

	/** Loads the months and as many stops as are shown again. */
	async refresh(): Promise<void> {
		const vehicle = this.vehicle;
		if (vehicle === null) return;
		const run = (this.#run += 1);
		const { filter } = this;
		const wanted = searchOf(filter);
		// Another filter starts with one page.
		this.#count = wanted === this.#shown ? (this.stops?.length ?? 0) : 0;
		this.loading = true;
		this.failure = null;
		try {
			const limit = this.#count > FIRST ? BATCH_MAX : undefined;
			const [months, first] = await Promise.all([
				api.fuelStopMonths(vehicle, filter),
				api.fuelStops(vehicle, null, filter, limit)
			]);
			const stops = first.stops;
			let next = first.next_cursor ?? null;
			while (run === this.#run && next !== null && stops.length < this.#count) {
				const page = await api.fuelStops(vehicle, next, filter, limit);
				stops.push(...page.stops);
				next = page.next_cursor ?? null;
			}
			if (run !== this.#run) return;
			if (this.#count <= FIRST && stops.length > FIRST) {
				stops.length = FIRST;
				next = stops[FIRST - 1].id;
			}
			this.months = months;
			this.stops = stops;
			this.next = next;
			this.matching = first.matching;
			this.years = first.years;
			this.filtered = true;
			this.#shown = wanted;
			if (this.#account !== null && wanted === '') {
				void saveStops(this.#account, vehicle, {
					stops: stops.slice(0, FIRST),
					more: next !== null || stops.length > FIRST,
					months
				});
			}
		} catch (caught) {
			const failure = failureOf(caught);
			// The rows on the screen belong to another filter: they are no answer to this one.
			const other = this.stops !== null && wanted !== this.#shown;
			if (run === this.#run && (this.stops === null || other) && unreachable(failure)) {
				// Without a connection: the newest stops of the last time, which cannot be searched here.
				const saved = this.#account && (await savedStops(this.#account, vehicle));
				if (run === this.#run && saved) {
					this.months = saved.months;
					this.stops = saved.stops;
					this.next = saved.more ? (saved.stops.at(-1)?.id ?? null) : null;
					this.years = [...new Set(saved.months.map(({ month }) => Number(month.slice(0, 4))))];
					this.matching = null;
					this.filtered = wanted === '';
					this.#shown = wanted;
				} else if (run === this.#run && other) this.#none();
			} else if (run === this.#run && other) this.#none();
			if (run === this.#run) this.failure = failure;
		} finally {
			if (run === this.#run) this.loading = false;
		}
	}

	#none(): void {
		this.stops = this.next = this.matching = null;
		this.months = [];
	}

	/**
	 * The filter to load with. Another one ends the selection: its stops would mostly not be on the screen any more, and
	 * nobody deletes what they cannot see.
	 */
	ask(filter: Filter): boolean {
		if (searchOf(filter) === searchOf(this.filter)) return false;
		selection.clear();
		this.filter = filter;
		return true;
	}

	/** Shows other stops. A search that still runs is overtaken. */
	choose(filter: Filter): Promise<void> {
		return this.ask(filter) ? this.refresh() : Promise.resolve();
	}

	/** The filter shows something else than the whole history. */
	get active(): boolean {
		return isFiltered(this.filter);
	}

	/** Loads the next page. */
	async more(): Promise<void> {
		const { vehicle, next, filter } = this;
		if (vehicle === null || next === null || this.loading) return;
		// Below the newest stops of this device come those of the filter, not the next ones: start over.
		if (!this.filtered) return this.refresh();
		const run = (this.#run += 1);
		this.loading = true;
		this.failure = null;
		try {
			const page = await api.fuelStops(vehicle, next, filter);
			if (run !== this.#run) return;
			this.stops = [...(this.stops ?? []), ...page.stops];
			this.next = page.next_cursor ?? null;
		} catch (caught) {
			if (run === this.#run) this.failure = failureOf(caught);
		} finally {
			if (run === this.#run) this.loading = false;
		}
	}

	/** A loaded stop, to show its page at once. */
	find(account: string | undefined, id: string): { vehicle: string; stop: FuelStop } | null {
		const stop = this.stops?.find((other) => other.id === id);
		return stop && this.vehicle !== null && this.#account === account
			? { vehicle: this.vehicle, stop }
			: null;
	}

	/** Takes deleted stops out before the list is loaded again. */
	drop(...ids: string[]): void {
		const gone = new Set(ids);
		selection.drop(gone);
		this.stops = this.stops?.filter((stop) => !gone.has(stop.id)) ?? null;
	}
}

export const stopHistory = new History();
