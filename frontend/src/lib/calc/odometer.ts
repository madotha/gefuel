/**
 * Odometer order of a vehicle's stops (concept/architecture.md, section 5, "Odometer order").
 *
 * Mirrors `backend/crates/calc/src/odometer.rs` one to one:
 *
 *   checkOdometerOrder  check_odometer_order  a stop's odometer lies between its neighbours'
 *   odometerConflicts   odometer_conflicts    the same for every stop of a list, in one pass
 *
 * The neighbours are the nearest earlier and the nearest later stop (by occurredAt) with a
 * known odometer. Equal readings are allowed (two fills without driving in between). Stops at
 * the same instant never conflict: they are ordered by their odometer.
 */
import { compareInstants, instantKey } from './consumption.ts';
import { type Decimal, compare } from './decimal.ts';

/** What the order check needs of a fuel stop (a ConsumptionStop has these fields too). */
export interface OdometerStop {
	id: string;
	/** RFC 3339 with an offset. */
	occurredAt: string;
	/** null: unknown (never compared). */
	odometerKm: Decimal | null;
}

/** The odometer does not fit between these neighbours; null: there is no such stop. */
export interface OdometerOutOfOrder {
	previous: OdometerStop | null;
	next: OdometerStop | null;
}

type Known = OdometerStop & { odometerKm: Decimal };

/**
 * Checks `stop` against the vehicle's other stops (not deleted, in any order); null: in order. An
 * entry with the id of `stop` itself is skipped, so an edit can pass all stops of the vehicle.
 */
export function checkOdometerOrder(
	stops: readonly OdometerStop[],
	stop: OdometerStop
): OdometerOutOfOrder | null {
	const odometer = stop.odometerKm;
	if (odometer === null) return null;
	let previous: Known | null = null;
	let next: Known | null = null;
	for (const other of stops) {
		if (other.id === stop.id || other.odometerKm === null) continue;
		const candidate: Known = { ...other, odometerKm: other.odometerKm };
		const side = compareInstants(candidate.occurredAt, stop.occurredAt);
		if (side < 0 && (previous === null || order(candidate, previous) > 0)) previous = candidate;
		if (side > 0 && (next === null || order(candidate, next) < 0)) next = candidate;
	}
	const tooLow = previous !== null && compare(previous.odometerKm, odometer) > 0;
	const tooHigh = next !== null && compare(next.odometerKm, odometer) < 0;
	return tooLow || tooHigh ? { previous, next } : null;
}

/**
 * Every stop whose odometer does not fit, by time, with what `checkOdometerOrder` says of it against
 * all the others. For many stops at once (an import): sorted once, then one pass. `stops` in any
 * order, each id once.
 */
export function odometerConflicts<Stop extends OdometerStop>(
	stops: readonly Stop[]
): { stop: Stop; previous: Stop | null; next: Stop | null }[] {
	const known = stops
		.flatMap((stop) =>
			stop.odometerKm === null
				? []
				: [{ stop, at: instantKey(stop.occurredAt), odometer: stop.odometerKm }]
		)
		.sort((a, b) => {
			if (a.at !== b.at) return a.at < b.at ? -1 : 1;
			return compare(a.odometer, b.odometer) || (a.stop.id < b.stop.id ? -1 : 1);
		});
	const conflicts = [];
	let from = 0;
	while (from < known.length) {
		let to = from;
		while (to < known.length && known[to].at === known[from].at) to += 1;
		// Within one instant the readings rise: the highest one before, the lowest one after.
		const previous = from === 0 ? undefined : known[from - 1];
		const next = known.at(to);
		for (const { stop, odometer } of known.slice(from, to)) {
			const tooLow = previous !== undefined && compare(previous.odometer, odometer) > 0;
			const tooHigh = next !== undefined && compare(next.odometer, odometer) < 0;
			if (tooLow || tooHigh) {
				conflicts.push({ stop, previous: previous?.stop ?? null, next: next?.stop ?? null });
			}
		}
		from = to;
	}
	return conflicts;
}

/** occurredAt, then the odometer, then id. */
function order(a: Known, b: Known): number {
	return (
		compareInstants(a.occurredAt, b.occurredAt) ||
		compare(a.odometerKm, b.odometerKm) ||
		(a.id < b.id ? -1 : a.id > b.id ? 1 : 0)
	);
}
