import { selection } from './selection.svelte.ts';
import { saveStops, savedStops, unreachable } from '#lib/offline/cache.ts';
import {
	api,
	BATCH_MAX,
	failureOf,
	type Failure,
	type HistoryKind,
	type HistoryMatching,
	type HistoryMonth,
	type HistoryPage,
	type StopFilter
} from '#lib/api/client.ts';
import { cursorOf, entriesOf, stopsOf, type Entry } from './entry.ts';
import { isFiltered, NO_FILTER, searchOf, type Filter } from './filter.ts';
import { savedKind, saveKind } from './kind.ts';

/** Entries of the first page, which stay when the history is opened anew. */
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
	entries = $state.raw<Entry[] | null>(null);
	months = $state.raw<HistoryMonth[]>([]);
	/** Where the next page starts; null: everything is loaded. */
	next = $state<string | null>(null);
	/** Which entries are asked for. */
	filter = $state.raw<Filter>(NO_FILTER);
	/** The name of the station asked for; null: none is, or there is no answer yet. */
	station = $state<string | null>(null);
	/** The person's choice between fuel stops and costs; it counts once the vehicle has a cost. */
	#wish = $state<HistoryKind>(savedKind());
	hasCosts = $state(false);
	/** The rows are what was asked for. False: there is no connection to ask, and they are the newest fuel stops. */
	filtered = $state(true);
	/** Number, litres and money of everything that matches; null: not known (a copy on this device). */
	matching = $state.raw<HistoryMatching | null>(null);
	/** Every year with entries, newest first, whatever the filter says. */
	years = $state.raw<number[]>([]);
	loading = $state(false);
	/** Why the rows could not be loaded (again). It stays until there is an answer, or the list would jump with every attempt. */
	failure = $state.raw<Failure | null>(null);
	/** Why the next page could not be loaded: told at the end of the list, where it is missing. */
	older = $state.raw<Failure | null>(null);
	#account: string | null = null;
	/** Counts the loads: an answer that a later load overtook is dropped. */
	#run = 0;
	/** So many entries a load brings back, as far as there are any: what was shown when it started. */
	#count = 0;
	/** The kind and the filter the rows were loaded with. */
	#shown = '';

	/** At a station there are only fuel stops, whatever was chosen; the choice stays for afterwards. */
	get #wanted(): HistoryKind {
		return this.filter.station === null ? this.#wish : 'fuel';
	}

	/** What is shown: everything for a vehicle that has no cost, where there is nothing to choose. */
	get kind(): HistoryKind {
		return this.hasCosts ? this.#wanted : 'all';
	}

	/** There can be costs among the rows: the texts then speak of entries, not of fuel stops. */
	get mixed(): boolean {
		return this.hasCosts && this.#wanted !== 'fuel';
	}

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
		this.#account = this.vehicle = this.entries = this.next = null;
		this.failure = this.older = null;
		this.hasCosts = false;
		this.months = [];
		this.years = [];
		this.matching = null;
		this.filter = NO_FILTER;
		this.station = null;
		this.filtered = true;
		this.#shown = '';
		this.loading = false;
	}

	/** Back to the first page, when the history is opened from the top. */
	shorten(): void {
		// Also for a load that is on its way: it would bring the other pages back.
		this.#count = 0;
		if (this.entries === null || this.entries.length <= FIRST) return;
		this.entries = this.entries.slice(0, FIRST);
		this.next = cursorOf(this.entries[FIRST - 1]);
	}

	/** The months and the first page. A vehicle without costs shows everything, whatever was chosen for another one. */
	async #start(
		vehicle: string,
		kind: HistoryKind,
		filter: StopFilter,
		limit?: number
	): Promise<{ kind: HistoryKind; months: HistoryMonth[]; first: HistoryPage }> {
		const [months, first] = await Promise.all([
			api.historyMonths(vehicle, kind, filter),
			api.history(vehicle, kind, null, filter, limit)
		]);
		if (kind === 'costs' && !first.has_costs) return this.#start(vehicle, 'all', filter, limit);
		return { kind, months, first };
	}

	/** Loads the months and as many entries as are shown again. */
	async refresh(): Promise<void> {
		const vehicle = this.vehicle;
		if (vehicle === null) return;
		const run = (this.#run += 1);
		const { filter } = this;
		const wish = this.#wanted;
		const wanted = wish + searchOf(filter);
		// Another filter starts with one page.
		this.#count = wanted === this.#shown ? (this.entries?.length ?? 0) : 0;
		this.loading = true;
		// With nothing on the screen it says that it is loading.
		if (this.entries === null) this.failure = null;
		try {
			const limit = this.#count > FIRST ? BATCH_MAX : undefined;
			const { kind, months, first } = await this.#start(vehicle, wish, filter, limit);
			const entries = entriesOf(first);
			let next = first.next_cursor ?? null;
			while (run === this.#run && next !== null && entries.length < this.#count) {
				const page = await api.history(vehicle, kind, next, filter, limit);
				entries.push(...entriesOf(page));
				next = page.next_cursor ?? null;
			}
			if (run !== this.#run) return;
			if (this.#count <= FIRST && entries.length > FIRST) {
				entries.length = FIRST;
				next = cursorOf(entries[FIRST - 1]);
			}
			this.months = months;
			this.entries = entries;
			this.next = next;
			this.matching = first.matching;
			this.years = first.years;
			this.station = first.station ?? null;
			this.hasCosts = first.has_costs;
			this.filtered = true;
			this.#shown = wanted;
			this.failure = this.older = null;
			const stops = stopsOf(entries).slice(0, FIRST);
			// Only the fuel stops: what the next one at a pump without reception needs. A page of nothing but costs says nothing.
			if (
				this.#account !== null &&
				kind !== 'costs' &&
				!isFiltered(filter) &&
				(stops.length > 0 || next === null)
			) {
				void saveStops(this.#account, vehicle, {
					stops,
					more: next !== null || entries.length > FIRST,
					months,
					has_costs: first.has_costs
				});
			}
		} catch (caught) {
			const failure = failureOf(caught);
			// The rows on the screen belong to another filter: they are no answer to this one.
			const other = this.entries !== null && wanted !== this.#shown;
			if (run === this.#run && (this.entries === null || other) && unreachable(failure)) {
				// Without a connection: the newest stops of the last time, which cannot be searched here.
				const saved = this.#account && (await savedStops(this.#account, vehicle));
				if (run === this.#run && saved) {
					const last = saved.stops.at(-1);
					this.months = saved.months.filter(({ stop_count }) => stop_count > 0);
					this.entries = saved.stops;
					this.next = saved.more && last ? cursorOf(last) : null;
					this.years = [...new Set(this.months.map(({ month }) => Number(month.slice(0, 4))))];
					this.matching = null;
					this.hasCosts = saved.has_costs ?? false;
					this.filtered = !isFiltered(filter) && !this.mixed;
					this.#shown = wanted;
				} else if (run === this.#run && other) this.#none();
			} else if (run === this.#run && other) this.#none();
			if (run === this.#run) this.failure = failure;
		} finally {
			if (run === this.#run) this.loading = false;
		}
	}

	#none(): void {
		this.entries = this.next = this.matching = null;
		this.months = [];
	}

	/**
	 * The filter to load with. Another one ends the selection: its entries would mostly not be on the screen any more, and
	 * nobody deletes what they cannot see.
	 */
	ask(filter: Filter): boolean {
		if (searchOf(filter) === searchOf(this.filter)) return false;
		selection.clear();
		if (filter.station !== this.filter.station) this.station = null;
		this.filter = filter;
		return true;
	}

	/** Fuel stops, costs or both, from now on. */
	show(kind: HistoryKind): Promise<void> {
		if (kind === this.#wish) return Promise.resolve();
		selection.clear();
		this.#wish = kind;
		saveKind(kind);
		return this.refresh();
	}

	/** Shows other entries. A search that still runs is overtaken. */
	choose(filter: Filter): Promise<void> {
		return this.ask(filter) ? this.refresh() : Promise.resolve();
	}

	/** The filter shows something else than the whole history. */
	get active(): boolean {
		return isFiltered(this.filter);
	}

	/** Loads the next page. */
	async more(): Promise<void> {
		const { vehicle, next, filter, kind } = this;
		if (vehicle === null || next === null || this.loading) return;
		// Below the newest stops of this device come those of the filter, not the next ones: start over.
		if (!this.filtered) {
			await this.refresh();
			this.older = this.failure;
			return;
		}
		const run = (this.#run += 1);
		this.loading = true;
		try {
			const page = await api.history(vehicle, kind, next, filter);
			if (run !== this.#run) return;
			this.entries = [...(this.entries ?? []), ...entriesOf(page)];
			this.next = page.next_cursor ?? null;
			this.older = null;
		} catch (caught) {
			if (run === this.#run) this.older = failureOf(caught);
		} finally {
			if (run === this.#run) this.loading = false;
		}
	}

	/** A loaded entry, to show its page at once. */
	find(account: string | undefined, id: string): { vehicle: string; entry: Entry } | null {
		const entry = this.entries?.find((other) => other.id === id);
		return entry && this.vehicle !== null && this.#account === account
			? { vehicle: this.vehicle, entry }
			: null;
	}

	/** Takes deleted entries out before the list is loaded again. */
	drop(...ids: string[]): void {
		const gone = new Set(ids);
		selection.drop(gone);
		this.entries = this.entries?.filter((entry) => !gone.has(entry.id)) ?? null;
	}
}

export const stopHistory = new History();
