// Runs the shared odometer order vectors in testdata/calc/odometer.json; the Rust crate runs the
// same file (backend/crates/calc/tests/odometer_vectors.rs).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { dec } from './decimal.ts';
import { type OdometerStop, checkOdometerOrder, odometerConflicts } from './odometer.ts';

interface StopInput {
	id: string;
	occurred_at: string;
	odometer_km: string | null;
}

interface Case {
	id: string;
	name: string;
	stops: StopInput[];
	stop: StopInput;
	ok?: boolean;
	conflict?: { previous: string | null; next: string | null };
}

interface List {
	id: string;
	name: string;
	stops: StopInput[];
	conflicts: { id: string; previous: string | null; next: string | null }[];
}

const vectors: { cases: Case[]; lists: List[] } = JSON.parse(
	readFileSync(new URL('../../../../testdata/calc/odometer.json', import.meta.url), 'utf8')
);

const toStop = (s: StopInput): OdometerStop => ({
	id: s.id,
	occurredAt: s.occurred_at,
	odometerKm: s.odometer_km === null ? null : dec(s.odometer_km)
});

const conflictsOf = (stops: OdometerStop[]) =>
	odometerConflicts(stops).map(({ stop, previous, next }) => ({
		id: stop.id,
		previous: previous?.id ?? null,
		next: next?.id ?? null
	}));

describe('odometer order vectors (testdata/calc/odometer.json)', () => {
	it('has every case of table O', () => {
		expect(vectors.cases.length).toBeGreaterThanOrEqual(14);
	});

	for (const vector of vectors.cases) {
		it(`${vector.id}: ${vector.name}`, () => {
			const stops = vector.stops.map(toStop);
			for (const order of [stops, [...stops].reverse()]) {
				const got = checkOdometerOrder(order, toStop(vector.stop));
				const ids = got && { previous: got.previous?.id ?? null, next: got.next?.id ?? null };
				expect(ids).toEqual(vector.ok ? null : vector.conflict);
				const typed = toStop(vector.stop);
				const all = [...order.filter(({ id }) => id !== typed.id), typed];
				const listed = conflictsOf(all).find(({ id }) => id === typed.id);
				expect(listed ?? null).toEqual(vector.ok ? null : { id: typed.id, ...vector.conflict });
			}
		});
	}

	for (const list of vectors.lists) {
		it(`${list.id}: ${list.name}`, () => {
			const stops = list.stops.map(toStop);
			for (const order of [stops, [...stops].reverse()]) {
				expect(conflictsOf(order)).toEqual(list.conflicts);
			}
			for (const stop of stops) {
				const alone = checkOdometerOrder(stops, stop) !== null;
				expect(alone, stop.id).toBe(list.conflicts.some(({ id }) => id === stop.id));
			}
		});
	}
});
