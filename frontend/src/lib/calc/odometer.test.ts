// Runs the shared odometer order vectors in testdata/calc/odometer.json; the Rust crate runs the
// same file (backend/crates/calc/tests/odometer_vectors.rs).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { dec } from './decimal.ts';
import { type OdometerStop, checkOdometerOrder } from './odometer.ts';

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

const vectors: { cases: Case[] } = JSON.parse(
	readFileSync(new URL('../../../../testdata/calc/odometer.json', import.meta.url), 'utf8')
);

const toStop = (s: StopInput): OdometerStop => ({
	id: s.id,
	occurredAt: s.occurred_at,
	odometerKm: s.odometer_km === null ? null : dec(s.odometer_km)
});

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
			}
		});
	}
});
