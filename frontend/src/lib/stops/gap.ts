import type { FuelStop } from '#lib/api/client.ts';
import {
	add,
	compare,
	compareInstants,
	dec,
	formatDecimal,
	isAnchor,
	isPositive,
	mul,
	per100Km,
	segments,
	sortStops,
	sub,
	type ConsumptionStop,
	type Decimal
} from '#lib/calc/index.ts';
import { formatDecimals } from '#lib/number.ts';
import { timelineOf } from '#lib/offline/provisional.ts';
import { m } from '#lib/paraglide/messages.js';
import { typedStop, type Known } from './consumption.ts';
import type { StopValues } from './form.ts';
import { kilometres } from './trips.ts';

/**
 * Numbers that suggest that a stop before this one was not logged, for whoever uses no trip meter.
 * - `tank`: further than one tank brings;
 * - `consumption`: litres are missing, so it is far below the usual one.
 */
export type Gap =
	{ kind: 'tank'; km: Decimal } | { kind: 'consumption'; value: Decimal; usual: Decimal };

/** Measured stretches of this vehicle before the stop. With fewer nobody knows what is usual. */
const ENOUGH = 5;
/** A forgotten stop of the usual size leaves half of the litres, a small one two thirds; a long way on the motorway saves a quarter. */
const FAR_BELOW = dec('0.65');
/** Of what a full tank brings at the lowest consumption so far: a tank holds some litres more than its size, and a calm trip needs less. */
const BEYOND_TANK = dec('1.4');
/** Further than that is rather a wrong digit in the odometer, and that is what the form then asks about. */
export const TOO_FAR_KM = dec('5000');

const HUNDRED = dec('100');

/**
 * `stop` against the vehicle's own history. Null: nothing to ask, or not enough is known for sure. Also after a partial
 * fill or a stop without a reading, where the stretch is not measured from the stop before. The mark on `stop` itself
 * does not count here.
 */
export function gapBefore(
	stop: ConsumptionStop,
	known: Known | null,
	tankSize: string | null | undefined
): Gap | null {
	const at = stop.occurredAt;
	if (known === null || stop.odometerKm === null) return null;
	if (known.until !== null && compareInstants(at, known.until) > 0) return null;
	const before = sortStops(
		known.stops.filter(
			({ id, occurredAt }) => id !== stop.id && compareInstants(occurredAt, at) < 0
		)
	);
	const last = before.at(-1);
	if (!last || !isAnchor(last) || last.odometerKm === null) return null;
	const between = (instant: string) =>
		compareInstants(instant, at) < 0 && compareInstants(last.occurredAt, instant) < 0;
	if (known.unsure.some(between)) return null;
	const km = sub(stop.odometerKm, last.odometerKm);
	if (!isPositive(km) || compare(km, TOO_FAR_KM) > 0) return null;

	const measured = segments(before).filter((segment) => !segment.void);
	if (measured.length < ENOUGH) return null;
	const sum = (of: (segment: (typeof measured)[number]) => Decimal) =>
		measured.reduce((all, segment) => add(all, of(segment)), dec('0'));
	const usual = per100Km(
		sum((segment) => segment.volumeL),
		sum((segment) => segment.distanceKm)
	);
	// The lowest value but one: a stop that was forgotten once, and never marked, does not count as usual.
	const lowest = measured
		.map((segment) => per100Km(segment.volumeL, segment.distanceKm))
		.filter((value) => value !== null)
		.sort(compare)[1];
	if (usual === null) return null;

	if (tankSize) {
		// The size may be typed too small: what went in at once fits, too.
		const tank = [stop, ...before]
			.map(({ volumeL }) => volumeL)
			.reduce((most, litres) => (compare(litres, most) > 0 ? litres : most), dec(tankSize));
		if (compare(mul(km, lowest), mul(mul(tank, HUNDRED), BEYOND_TANK)) > 0)
			return { kind: 'tank', km };
	}
	// A partial fill does not say how much was used.
	const value = stop.isFull ? per100Km(stop.volumeL, km) : null;
	const low = value && compare(value, mul(usual, FAR_BELOW)) < 0 && compare(value, lowest) < 0;
	return low ? { kind: 'consumption', value, usual } : null;
}

/** The same for what is typed so far. */
export function typedGap(
	values: StopValues,
	known: Known | null,
	tankSize: string | null | undefined,
	id: string,
	exactAt: string | null = null
): Gap | null {
	const stop = typedStop(values, id, exactAt);
	return stop && gapBefore(stop, known, tankSize);
}

/** And for a stored stop. */
export const storedGap = (
	stop: FuelStop,
	known: Known | null,
	tankSize: string | null | undefined
): Gap | null => gapBefore(timelineOf(stop), known, tankSize);

/** What suggests it, as a sentence. The question and the button are the ones of trip A. */
export function gapText(gap: Gap): string {
	const litres = (value: Decimal) => formatDecimals(formatDecimal(value), 1);
	return gap.kind === 'tank'
		? m.stop_gap_tank({ km: kilometres(gap.km) })
		: m.stop_gap_consumption({ value: litres(gap.value), usual: litres(gap.usual) });
}
