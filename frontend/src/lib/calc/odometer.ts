/**
 * Odometer order of a vehicle's stops (concept/architecture.md, section 5, "Odometer order").
 *
 * Mirrors `backend/crates/calc/src/odometer.rs` one to one:
 *
 *   checkOdometerOrder  check_odometer_order  a stop's odometer lies between its neighbours'
 *
 * The neighbours are the nearest earlier and the nearest later stop (by occurredAt) with a
 * known odometer. Equal readings are allowed (two fills without driving in between). Stops at
 * the same instant never conflict: they are ordered by their odometer.
 */
import { compareInstants } from './consumption.ts';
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

/** occurredAt, then the odometer, then id. */
function order(a: Known, b: Known): number {
	return (
		compareInstants(a.occurredAt, b.occurredAt) ||
		compare(a.odometerKm, b.odometerKm) ||
		(a.id < b.id ? -1 : a.id > b.id ? 1 : 0)
	);
}
