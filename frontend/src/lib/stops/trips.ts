import type { FuelStop } from '#lib/api/client.ts';
import {
	add,
	compare,
	compareInstants,
	dec,
	formatDecimal,
	isPositive,
	parseDecimal,
	sub,
	type Decimal
} from '#lib/calc/index.ts';
import { decimalText, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { odometerOf, withOffset, type StopValues } from './form.ts';
import type { Known } from './consumption.ts';

/** What the comparison of the trip meters needs of a stop. */
export type TripStop = Pick<FuelStop, 'id' | 'occurred_at' | 'missed_previous'> & {
	odometer_km?: string | null;
	trip_a_km?: string | null;
	trip_b_km?: string | null;
};

/**
 * What a trip meter that is far off can mean:
 * - `missing`: kilometres that trip A does not know, so a stop is probably not logged;
 * - `not_reset`: trip A holds the stretch before too;
 * - `odometer`: both trip meters agree, only the odometer does not;
 * - `more`: trip A is higher, and nothing explains it.
 */
export type TripDoubt = 'missing' | 'not_reset' | 'odometer' | 'more';

export interface TripComparison {
	/** Trip A against the odometer; null: there is nothing to compare. */
	a: {
		/** By the odometer, since the last stop with a reading. */
		distance: Decimal;
		/** How far they are apart, without a sign. */
		difference: Decimal;
		/** null: they match. */
		doubt: TripDoubt | null;
		/** "A stop before is missing" is set in this stretch: a difference is expected. */
		marked: boolean;
	} | null;
	/** Trip B since the last stop that has one; null: none, or it started again. */
	b: {
		increase: Decimal;
		/** It is this far from the odometer on the same stretch; null: it matches, or that is not known. */
		apart: Decimal | null;
	} | null;
}

/** Two readings in whole kilometres and one of the trip meter are up to about 1 km apart; up to here it is a match. */
const TOLERANCE = dec('2');

const number = (text: string | null | undefined): Decimal | null =>
	text ? parseDecimal(text) : null;
const size = (value: Decimal): Decimal =>
	value.units < 0n ? { ...value, units: -value.units } : value;
const close = (a: Decimal, b: Decimal): boolean => compare(size(sub(a, b)), TOLERANCE) <= 0;

/**
 * The trip meters of `stop` against the odometer. `others`: the vehicle's stops, in any order, without a gap between
 * `stop` and the oldest of them. Nothing here is stored: a stop added, changed or deleted later corrects it by itself.
 */
export function compareTrips(stop: TripStop, others: readonly TripStop[]): TripComparison {
	const reading = number(stop.odometer_km);
	const [tripA, tripB] = [number(stop.trip_a_km), number(stop.trip_b_km)];
	const before = others
		.filter(
			({ id, occurred_at }) => id !== stop.id && compareInstants(occurred_at, stop.occurred_at) < 0
		)
		.sort((x, y) => compareInstants(y.occurred_at, x.occurred_at));

	// Trip B: a smaller value than before is a reset, or the meter started again at 0.
	const lastB = before.find((other) => number(other.trip_b_km) !== null);
	const grown = tripB && lastB ? sub(tripB, dec(lastB.trip_b_km ?? '0')) : null;
	const increase = grown && grown.units >= 0n ? grown : null;

	// Trip A: back to the last known reading, with the trips of the stops between.
	const start = before.findIndex((other) => number(other.odometer_km) !== null);
	const between = start === -1 ? [] : before.slice(0, start);
	const trips = [tripA, ...between.map((other) => number(other.trip_a_km))];
	const distance =
		start === -1 || reading === null ? null : sub(reading, dec(before[start].odometer_km ?? '0'));
	const sum = trips.reduce<Decimal | null>((all, km) => all && km && add(all, km), dec('0'));

	let a: TripComparison['a'] = null;
	if (distance && distance.units >= 0n && sum) {
		const same = lastB === before[start] ? increase : null;
		a = {
			distance,
			difference: size(sub(distance, sum)),
			doubt: close(distance, sum) ? null : doubtOf(distance, sum, same, before[0]),
			marked: [stop, ...between].some((other) => other.missed_previous)
		};
	}

	const readB = number(lastB?.odometer_km);
	const roadB = readB && reading ? sub(reading, readB) : null;
	return {
		a,
		b: increase && {
			increase,
			apart: roadB && !close(roadB, increase) ? size(sub(roadB, increase)) : null
		}
	};
}

function doubtOf(
	distance: Decimal,
	sum: Decimal,
	increaseB: Decimal | null,
	last: TripStop
): TripDoubt {
	if (increaseB && close(increaseB, sum)) return 'odometer';
	if (isPositive(sub(distance, sum))) return 'missing';
	const lastA = number(last.trip_a_km);
	// Of the stop before only: with stops between, their trips are in the sum already.
	return lastA && number(last.odometer_km) && close(sub(sum, distance), lastA)
		? 'not_reset'
		: 'more';
}

/** What is known about the stops before, from `KnownStops`. */
export type KnownTrips = Pick<Known, 'until' | 'unsure'> & { logged: readonly TripStop[] };

/** Null while nothing certain is known about the stops before: rather no comparison than a wrong question. */
export function knownTrips(stop: TripStop, known: KnownTrips | null): TripComparison | null {
	const at = stop.occurred_at;
	if (known === null || (known.until !== null && compareInstants(at, known.until) > 0)) return null;
	const before = (instant: string) => compareInstants(instant, at) < 0;
	const read = known.logged.filter((other) => other.odometer_km && before(other.occurred_at));
	// A stop that somebody made, but whose values are wrong, stands between this one and the last reading.
	const unsure = known.unsure.some(
		(instant) =>
			before(instant) && read.every((other) => compareInstants(other.occurred_at, instant) < 0)
	);
	return unsure ? null : compareTrips(stop, known.logged);
}

/** The same for what is typed so far. */
export function typedTrips(
	values: StopValues,
	known: KnownTrips | null,
	id: string,
	exactAt: string | null = null
): TripComparison | null {
	const at =
		exactAt?.slice(0, 16) === values.occurred_at ? exactAt : withOffset(values.occurred_at);
	if (at === null) return null;
	const odometer = odometerOf(values);
	return knownTrips(
		{
			id: id || 'typed',
			occurred_at: at,
			missed_previous: values.missed_previous,
			odometer_km: odometer && formatDecimal(odometer),
			trip_a_km: decimalText(values.trip_a_km),
			trip_b_km: decimalText(values.trip_b_km)
		},
		known
	);
}

export const kilometres = (value: Decimal): string => formatNumber(formatDecimal(value));

/** What to check when a trip meter is far off. */
export function doubtQuestion(doubt: TripDoubt): string {
	switch (doubt) {
		case 'missing':
			return m.trip_ask_missing();
		case 'not_reset':
			return m.trip_ask_not_reset();
		case 'odometer':
			return m.trip_ask_odometer();
		case 'more':
			return m.trip_ask_more();
	}
}

/** How far trip A and the odometer are apart, as a sentence. */
export function apartText(doubt: TripDoubt, difference: Decimal): string {
	const km = kilometres(difference);
	return doubt === 'missing' ? m.stop_trip_missing({ km }) : m.stop_trip_apart({ km });
}
