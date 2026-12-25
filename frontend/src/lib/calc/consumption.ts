/**
 * Consumption and cost per 100 km of a vehicle's stops (concept/architecture.md, section 5,
 * "Consumption").
 *
 * Mirrors `backend/crates/calc/src/consumption.rs` one to one:
 *
 *   sortStops         sort_stops          occurred_at, then odometer (unknown last), then id
 *   segments          segments            anchor-to-anchor segments with litres, km, cost, void
 *   stopConsumptions  stop_consumptions   per stop: the consumption of the segment an anchor ends
 *   periodSummary     period_summary      totals and averages for a range of local dates
 *   per100Km          per_100_km          amount / distance x 100, 2 decimals
 *
 * Every function takes the vehicle's stops (not deleted) in any order and sorts them itself, so
 * the order they come in never changes a result. Sums (litres, km, money) are exact; only the
 * values per 100 km are rounded, once, to 2 decimals (half away from zero). Dates are ISO
 * strings (YYYY-MM-DD); occurredAt is an RFC 3339 instant with an offset.
 *
 * What measures stretches also takes FullAtPurchase: null for a vehicle of which nobody says that
 * it was bought with a full tank.
 */
import { type Decimal, add, compare, dec, divRound, isPositive, mul, sub } from './decimal.ts';

export const PER_100_KM_DECIMALS = 2;

const ZERO = dec('0');
const HUNDRED = dec('100');

/** What consumption needs of a fuel stop. */
export interface ConsumptionStop {
	id: string;
	occurredAt: string;
	localDate: string;
	/** null: unknown (the stop can never be an anchor). */
	odometerKm: Decimal | null;
	isFull: boolean;
	/** A fuel-up before this stop was not logged: voids the segment this stop lies in. */
	missedPrevious: boolean;
	volumeL: Decimal;
	/** The amount paid in the vehicle's currency. */
	paidTotalVehicle: Decimal;
}

/** The vehicle was bought with a full tank and this reading: a measuring point before the first
 * stop, like a full stop whose litres nobody asks for. */
export interface FullAtPurchase {
	/** null: not known. */
	date: string | null;
	odometerKm: Decimal;
}

/** The reading the first stretch starts with. null when a stop contradicts the purchase (it is
 * dated before it, or its reading is lower): then nobody knows what was in the tank. */
function startReading(
	purchase: FullAtPurchase | null,
	stops: readonly ConsumptionStop[]
): Decimal | null {
	if (purchase === null) return null;
	const { date, odometerKm } = purchase;
	const fits = stops.every(
		(stop) =>
			(date === null || stop.localDate >= date) &&
			(stop.odometerKm === null || compare(stop.odometerKm, odometerKm) >= 0)
	);
	return fits ? odometerKm : null;
}

/** From one anchor to the next; litres and cost of the stops after startId up to endId. */
export interface Segment {
	/** null: the purchase with a full tank. */
	startId: string | null;
	endId: string;
	endLocalDate: string;
	distanceKm: Decimal;
	volumeL: Decimal;
	costVehicle: Decimal;
	/** A stop in it is flagged missedPrevious, or the distance is not positive. */
	void: boolean;
	/** null if void. */
	lPer100Km: Decimal | null;
	costPer100Km: Decimal | null;
}

/** null: not an anchor or the first anchor; 'void': an anchor ending a void segment. */
export type StopConsumption = Decimal | 'void' | null;

export interface StopResult {
	id: string;
	consumption: StopConsumption;
}

/** See period_summary in the Rust crate: stop totals by the stops' local dates, averages over
 * the non-void segments whose end anchor's local date is in the range. */
export interface PeriodSummary {
	stopCount: number;
	volumeL: Decimal;
	costVehicle: Decimal;
	/** Non-void segments ending in the range. */
	segmentCount: number;
	distanceKm: Decimal;
	segmentVolumeL: Decimal;
	segmentCostVehicle: Decimal;
	lPer100Km: Decimal | null;
	costPer100Km: Decimal | null;
}

/** A full stop with a known odometer: only anchors start or end a segment. */
export const isAnchor = (stop: ConsumptionStop): boolean => stop.isFull && stop.odometerKm !== null;

/** amount / distanceKm x 100, rounded to 2 decimals; null unless the distance is positive. */
export function per100Km(amount: Decimal, distanceKm: Decimal): Decimal | null {
	if (!isPositive(distanceKm)) return null;
	return divRound(mul(amount, HUNDRED), distanceKm, PER_100_KM_DECIMALS);
}

const INSTANT = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$/i;

/** An RFC 3339 instant as exact nanoseconds since the epoch (no float rounding of fractions). */
export function instantKey(text: string): bigint {
	const match = INSTANT.exec(text);
	const millis = match ? Date.parse(match[1] + match[3]) : NaN;
	if (!match || Number.isNaN(millis)) throw new RangeError(`not an RFC 3339 instant: ${text}`);
	return BigInt(millis) * 1_000_000n + BigInt((match[2] ?? '').padEnd(9, '0'));
}

/** -1, 0 or 1: which of two RFC 3339 instants comes first. */
export function compareInstants(a: string, b: string): number {
	const x = instantKey(a);
	const y = instantKey(b);
	return x < y ? -1 : x > y ? 1 : 0;
}

function odometerOrder(a: Decimal | null, b: Decimal | null): number {
	if (a !== null && b !== null) return compare(a, b);
	if (a !== null) return -1;
	if (b !== null) return 1;
	return 0;
}

/** The order of stops: occurredAt, then the odometer (unknown last), then id. */
export function stopOrder(a: ConsumptionStop, b: ConsumptionStop): number {
	const instant = compareInstants(a.occurredAt, b.occurredAt);
	if (instant !== 0) return instant;
	const odometer = odometerOrder(a.odometerKm, b.odometerKm);
	if (odometer !== 0) return odometer;
	return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

/** The stops in stopOrder (a new array). */
export function sortStops(stops: readonly ConsumptionStop[]): ConsumptionStop[] {
	return [...stops].sort(stopOrder);
}

/** All segments, oldest first. Stops before the first anchor and after the last one belong
 * to no segment (the open one closes at the next anchor). A purchase with a full tank is an
 * anchor before all stops. */
export function segments(
	stops: readonly ConsumptionStop[],
	purchase: FullAtPurchase | null = null
): Segment[] {
	const result: Segment[] = [];
	const first = startReading(purchase, stops);
	let start: { id: string | null; odometer: Decimal } | null = first && {
		id: null,
		odometer: first
	};
	let volume = ZERO;
	let cost = ZERO;
	let broken = false;
	for (const stop of sortStops(stops)) {
		if (start) {
			volume = add(volume, stop.volumeL);
			cost = add(cost, stop.paidTotalVehicle);
			broken ||= stop.missedPrevious;
		}
		if (!stop.isFull || stop.odometerKm === null) continue;
		if (start) {
			const distance = sub(stop.odometerKm, start.odometer);
			const isVoid = broken || !isPositive(distance);
			result.push({
				startId: start.id,
				endId: stop.id,
				endLocalDate: stop.localDate,
				distanceKm: distance,
				volumeL: volume,
				costVehicle: cost,
				void: isVoid,
				lPer100Km: isVoid ? null : per100Km(volume, distance),
				costPer100Km: isVoid ? null : per100Km(cost, distance)
			});
		}
		start = { id: stop.id, odometer: stop.odometerKm };
		volume = ZERO;
		cost = ZERO;
		broken = false;
	}
	return result;
}

/** Every stop in stopOrder with what it shows: an anchor the consumption of the segment it
 * ends, every other stop nothing. */
export function stopConsumptions(
	stops: readonly ConsumptionStop[],
	purchase: FullAtPurchase | null = null
): StopResult[] {
	const byEnd = new Map(segments(stops, purchase).map((s) => [s.endId, s]));
	return sortStops(stops).map((stop) => {
		const segment = byEnd.get(stop.id);
		const consumption: StopConsumption = segment ? (segment.lPer100Km ?? 'void') : null;
		return { id: stop.id, consumption };
	});
}

const inRange = (date: string, from: string | null, to: string | null): boolean =>
	(from === null || date >= from) && (to === null || date <= to);

/** Totals and averages for the local dates from..to, inclusive (null: open end). */
export function periodSummary(
	stops: readonly ConsumptionStop[],
	from: string | null,
	to: string | null,
	purchase: FullAtPurchase | null = null
): PeriodSummary {
	let stopCount = 0;
	let volumeL = ZERO;
	let costVehicle = ZERO;
	for (const stop of stops) {
		if (!inRange(stop.localDate, from, to)) continue;
		stopCount += 1;
		volumeL = add(volumeL, stop.volumeL);
		costVehicle = add(costVehicle, stop.paidTotalVehicle);
	}
	let segmentCount = 0;
	let distanceKm = ZERO;
	let segmentVolumeL = ZERO;
	let segmentCostVehicle = ZERO;
	for (const segment of segments(stops, purchase)) {
		if (segment.void || !inRange(segment.endLocalDate, from, to)) continue;
		segmentCount += 1;
		distanceKm = add(distanceKm, segment.distanceKm);
		segmentVolumeL = add(segmentVolumeL, segment.volumeL);
		segmentCostVehicle = add(segmentCostVehicle, segment.costVehicle);
	}
	return {
		stopCount,
		volumeL,
		costVehicle,
		segmentCount,
		distanceKm,
		segmentVolumeL,
		segmentCostVehicle,
		lPer100Km: per100Km(segmentVolumeL, distanceKm),
		costPer100Km: per100Km(segmentCostVehicle, distanceKm)
	};
}
