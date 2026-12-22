// Runs the shared currency vectors in testdata/calc/fx.json; the Rust crate runs the same file
// (backend/crates/calc/tests/fx_vectors.rs).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { dec, formatDecimal } from './decimal.ts';
import { convertToVehicle, crossRate, resolveFx, validateFxRate } from './fx.ts';

interface Case {
	id: string;
	name: string;
	input: {
		stop_currency: string;
		vehicle_currency: string;
		local_date: string;
		paid_total: string;
		vehicle_decimals: number;
		typed_rate?: string;
		rates: { rate_date: string; currency: string; eur_rate: string }[];
	};
	expected?: Record<string, string | null>;
	errors?: { field: string; code: string }[];
}

const vectors: { cases: Case[] } = JSON.parse(
	readFileSync(new URL('../../../../testdata/calc/fx.json', import.meta.url), 'utf8')
);

function run({ input }: Case) {
	const result = resolveFx(
		input.stop_currency,
		input.vehicle_currency,
		input.local_date,
		input.typed_rate === undefined ? null : dec(input.typed_rate),
		input.rates.map((r) => ({
			rateDate: r.rate_date,
			currency: r.currency,
			eurRate: dec(r.eur_rate)
		}))
	);
	if (!result.ok) return { errors: [result.error] };
	const fx = result.value;
	return {
		expected: {
			fx_rate: formatDecimal(fx.rate),
			fx_source: fx.source,
			fx_rate_date: fx.rateDate,
			paid_total_vehicle: formatDecimal(
				convertToVehicle(dec(input.paid_total), fx.rate, input.vehicle_decimals)
			)
		}
	};
}

describe('currency vectors (testdata/calc/fx.json)', () => {
	it('has every case of table F', () => {
		const ids = vectors.cases.map((c) => c.id);
		for (const id of ['F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7a', 'F7b', 'F8', 'F9']) {
			expect(ids).toContain(id);
		}
	});

	for (const vector of vectors.cases) {
		it(`${vector.id}: ${vector.name}`, () => {
			const want = vector.expected ? { expected: vector.expected } : { errors: vector.errors };
			expect(run(vector)).toEqual(want);
		});
	}
});

describe('currency steps', () => {
	it('computes cross rates and conversions', () => {
		expect(formatDecimal(crossRate(dec('24.500'), dec('0.9412')))).toBe('0.03841633');
		expect(formatDecimal(crossRate(dec('0.9412'), dec('1')))).toBe('1.06247344');
		expect(formatDecimal(convertToVehicle(dec('1.00'), dec('0.125'), 2))).toBe('0.13');
	});

	it('checks typed rates', () => {
		expect(validateFxRate(dec('0.95'))).toBeNull();
		expect(validateFxRate(dec('10000000000'))).toEqual({ field: 'fx_rate', code: 'too_large' });
	});
});
