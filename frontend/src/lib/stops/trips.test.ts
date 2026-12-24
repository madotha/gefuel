import { describe, expect, it } from 'vitest';
import { formatDecimal } from '#lib/calc/index.ts';
import { compareTrips, knownTrips, typedTrips, type TripStop } from './trips.ts';
import { typed } from './samples.ts';

/** A stop on this day of December: odometer, trip A, trip B. */
const at = (
	day: number,
	odometer_km: string | null,
	trip_a_km: string | null = null,
	trip_b_km: string | null = null,
	missed_previous = false
): TripStop => ({
	id: `stop-${day}`,
	occurred_at: `2026-12-${String(day).padStart(2, '0')}T08:00:00+01:00`,
	odometer_km,
	trip_a_km,
	trip_b_km,
	missed_previous
});

/** Trip A as "distance, how far apart, doubt". */
const a = (stop: TripStop, ...others: TripStop[]) => {
	const found = compareTrips(stop, others).a;
	return (
		found && [formatDecimal(found.distance), formatDecimal(found.difference), found.doubt].join()
	);
};
const b = (stop: TripStop, ...others: TripStop[]) => {
	const found = compareTrips(stop, others).b;
	return found && [found.increase, found.apart].map((value) => value && formatDecimal(value));
};

describe('trip A against the odometer', () => {
	const before = at(1, '10000', '500');

	it('matches up to 2 km', () => {
		expect(a(at(9, '10662', '661.6'), before)).toBe('662,0.4,');
		expect(a(at(9, '10662', '664'), before)).toBe('662,2,');
		expect(a(at(9, '10662', '660'), before)).toBe('662,2,');
		expect(a(at(9, '10662', '659.9'), before)).toBe('662,2.1,missing');
	});

	it('knows what a difference can mean', () => {
		expect(a(at(9, '10662', '541.6'), before)).toBe('662,120.4,missing');
		// This distance and the one before it.
		expect(a(at(9, '10662', '1161.6'), before)).toBe('662,499.6,not_reset');
		expect(a(at(9, '10662', '700'), before)).toBe('662,38,more');
		expect(a(at(9, '10662', '1161.6'), at(1, '10000'))).toBe('662,499.6,more');
	});

	it('doubts the odometer when trip B agrees with trip A', () => {
		const last = at(1, '10000', '500', '3000');
		expect(a(at(9, '16062', '661.6', '3661.8'), last)).toBe('6062,5400.4,odometer');
		expect(a(at(9, '10062', '661.6', '3661.8'), last)).toBe('62,599.6,odometer');
		// A stop that is missing: B went on like the odometer.
		expect(a(at(9, '10662', '541.6', '3661.8'), last)).toBe('662,120.4,missing');
		// B of another stretch says nothing about this one.
		const older = [at(1, '10000', '500', '3000'), at(5, '10300', '300')];
		expect(a(at(9, '10662', '300', '3300'), ...older)).toBe('362,62,missing');
	});

	it('goes back to the last known reading, with the trips since', () => {
		const between = at(5, null, '300');
		expect(a(at(9, '10662', '361.8'), between, before)).toBe('662,0.2,');
		expect(a(at(9, '10662', '361.8'), at(5, null), before)).toBeNull();
	});

	it('compares nothing without a trip, a reading or a stop before', () => {
		expect(a(at(9, '10662'), before)).toBeNull();
		expect(a(at(9, null, '661.6'), before)).toBeNull();
		expect(a(at(9, '10662', '661.6'))).toBeNull();
		expect(a(at(9, '10662', '661.6'), at(10, '11000'))).toBeNull();
		// The server refuses such a reading.
		expect(a(at(9, '9000', '661.6'), before)).toBeNull();
	});

	it('expects a difference where a stop is marked as missing', () => {
		const marked = (stop: TripStop, ...others: TripStop[]) => compareTrips(stop, others).a?.marked;
		expect(marked(at(9, '10662', '541.6', null, true), before)).toBe(true);
		expect(marked(at(9, '10662', '100'), at(5, null, '300', null, true), before)).toBe(true);
		// Before the last reading: another stretch.
		expect(marked(at(9, '10662', '541.6'), at(1, '10000', '1', null, true))).toBe(false);
	});
});

describe('trip B since the last stop that has one', () => {
	it('grows, and is told apart from the odometer', () => {
		const older = [at(1, '10000', null, '3000'), at(5, '10300')];
		expect(b(at(9, '10662', null, '3661.8'), ...older)).toEqual(['661.8', null]);
		expect(b(at(9, '10662', null, '3600'), ...older)).toEqual(['600', '62']);
		expect(b(at(9, null, null, '3600'), ...older)).toEqual(['600', null]);
	});

	it('starts again after a reset or at the end of the meter', () => {
		expect(b(at(9, '10662', null, '61.8'), at(1, '10000', null, '9400'))).toBeNull();
		expect(b(at(9, '10662', null, '61.8'), at(1, '10000'))).toBeNull();
	});
});

describe('with what is known about the stops before', () => {
	const stop = at(9, '10662', '541.6');
	const known = { logged: [at(1, '10000')], until: null, unsure: [] as string[] };

	it('says nothing when a stop between may be missing here', () => {
		expect(knownTrips(stop, known)?.a?.doubt).toBe('missing');
		expect(knownTrips(stop, null)).toBeNull();
		expect(knownTrips(stop, { ...known, until: at(8, null).occurred_at })).toBeNull();
		expect(knownTrips(stop, { ...known, unsure: [at(5, null).occurred_at] })).toBeNull();
		expect(knownTrips(stop, { ...known, unsure: ['2026-11-30T08:00:00+01:00'] })).not.toBeNull();
	});

	it('reads what is typed', () => {
		const values = typed({ odometer_km: "10'662", trip_a_km: '661,6' });
		expect(typedTrips(values, known, '')?.a?.doubt).toBeNull();
		expect(typedTrips({ ...values, odometer_unknown: true }, known, '')?.a).toBeNull();
		expect(typedTrips({ ...values, trip_a_km: '' }, known, '')?.a).toBeNull();
	});
});
