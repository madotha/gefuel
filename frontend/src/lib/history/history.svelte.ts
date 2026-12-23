import { saveStops, savedStops, unreachable } from '#lib/offline/cache.ts';
import { api, failureOf, type Failure, type FuelStop, type MonthTotal } from '#lib/api/client.ts';

/** Stops of the first page, which stay when the history is opened anew. */
const FIRST = 50;

/**
 * The loaded part of a vehicle's history. It outlives the page, so coming back from a stop finds the same rows at
 * once and the browser can restore the scroll position; the rows are then loaded again in the background. In memory
 * only, for one account and vehicle at a time.
 */
class History {
	/** The vehicle the rows belong to. */
	vehicle = $state<string | null>(null);
	/** Newest first; null: nothing loaded yet. */
	stops = $state.raw<FuelStop[] | null>(null);
	months = $state.raw<MonthTotal[]>([]);
	/** Where the next page starts; null: everything is loaded. */
	next = $state<string | null>(null);
	loading = $state(false);
	failure = $state.raw<Failure | null>(null);
	#account: string | null = null;
	/** Counts the loads: an answer that a later load overtook is dropped. */
	#run = 0;

	/** Shows a vehicle's history: what is there already, and the current state as soon as it arrives. */
	open(account: string, vehicle: string): Promise<void> {
		if (this.#account !== account || this.vehicle !== vehicle) {
			this.clear();
			this.#account = account;
			this.vehicle = vehicle;
		}
		return this.refresh();
	}

	/** Forgets everything (another account or vehicle, signed out). */
	clear(): void {
		this.#run += 1;
		this.#account = this.vehicle = this.stops = this.next = this.failure = null;
		this.months = [];
		this.loading = false;
	}

	/** Back to the first page, when the history is opened from the top. */
	shorten(): void {
		if (this.stops === null || this.stops.length <= FIRST) return;
		this.stops = this.stops.slice(0, FIRST);
		this.next = this.stops[FIRST - 1].id;
	}

	/** Loads the months and as many stops as are shown again. */
	async refresh(): Promise<void> {
		const vehicle = this.vehicle;
		if (vehicle === null) return;
		const run = (this.#run += 1);
		this.loading = true;
		this.failure = null;
		try {
			const [months, first] = await Promise.all([
				api.fuelStopMonths(vehicle),
				api.fuelStops(vehicle)
			]);
			const stops = first.stops;
			let next = first.next_cursor ?? null;
			while (run === this.#run && next !== null && stops.length < (this.stops?.length ?? 0)) {
				const page = await api.fuelStops(vehicle, next);
				stops.push(...page.stops);
				next = page.next_cursor ?? null;
			}
			if (run !== this.#run) return;
			this.months = months;
			this.stops = stops;
			this.next = next;
			if (this.#account !== null) {
				void saveStops(this.#account, vehicle, {
					stops: stops.slice(0, FIRST),
					more: next !== null || stops.length > FIRST,
					months
				});
			}
		} catch (caught) {
			const failure = failureOf(caught);
			if (run === this.#run && this.stops === null && unreachable(failure)) {
				// Without a connection: the newest stops of the last time.
				const saved = this.#account && (await savedStops(this.#account, vehicle));
				if (run === this.#run && saved) {
					this.months = saved.months;
					this.stops = saved.stops;
					this.next = saved.more ? (saved.stops.at(-1)?.id ?? null) : null;
				}
			}
			if (run === this.#run) this.failure = failure;
		} finally {
			if (run === this.#run) this.loading = false;
		}
	}

	/** Loads the next page. */
	async more(): Promise<void> {
		const { vehicle, next } = this;
		if (vehicle === null || next === null || this.loading) return;
		const run = (this.#run += 1);
		this.loading = true;
		this.failure = null;
		try {
			const page = await api.fuelStops(vehicle, next);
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

	/** Takes a deleted stop out before the list is loaded again. */
	drop(id: string): void {
		this.stops = this.stops?.filter((stop) => stop.id !== id) ?? null;
	}
}

export const stopHistory = new History();
