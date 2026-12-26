import { goto, refreshAll } from '$app/navigation';
import { resolve } from '$app/paths';
import {
	api,
	failureOf,
	redirectFor,
	type Failure,
	type OdometerEstimate,
	type Plan,
	type Plans
} from '#lib/api/client.ts';

/**
 * The plans of the vehicles that were looked at, for the overview, "Costs" and its pages, and the form for a cost. In memory only: without a
 * connection there are none. Every page loads them again when it opens or the vehicle's data is loaded anew; what was there stays
 * in view meanwhile.
 */
interface Known {
	answer: Plans | null;
	/** Why the last loading did not work. */
	failure: Failure | null;
}
let known = $state.raw<Partial<Record<string, Known>>>({});
/** The newest request of each vehicle: an older answer that comes late is ignored. */
let runs: Partial<Record<string, number>> = {};
let count = 0;
/** The vehicles were asked for again once after "not found". */
let looked: string | null = null;

const keep = (id: string, now: Known) => (known = { ...known, [id]: now });

export const planList = {
	/** Null: not known (yet). */
	of: (id: string): Plan[] | null => known[id]?.answer?.plans ?? null,
	odometer: (id: string): OdometerEstimate | null => known[id]?.answer?.odometer ?? null,
	failure: (id: string): Failure | null => known[id]?.failure ?? null,
	async load(id: string): Promise<void> {
		const mine = (count += 1);
		runs[id] = mine;
		try {
			const answer = await api.plans(id);
			if (mine !== runs[id]) return;
			keep(id, { answer, failure: null });
			looked = null;
		} catch (caught) {
			if (mine !== runs[id]) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			keep(id, { answer: known[id]?.answer ?? null, failure });
			// Deleted, or no longer shared: ask once which vehicles there are now.
			if (failure.kind === 'problem' && failure.status === 404 && looked !== id) {
				looked = id;
				await refreshAll();
			}
		}
	},
	/** Signed out: nothing of the account stays. */
	clear(): void {
		runs = {};
		known = {};
	}
};
