// Runs the shared pricing vectors in testdata/calc/pricing.json; the Rust crate runs the same
// file (backend/crates/calc/tests/pricing_vectors.rs).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { dec, formatDecimal } from './decimal.ts';
import { type PaidEntry, type PriceEntry, computePricing, paidTotalWithCoupon } from './pricing.ts';

interface Case {
	id: string;
	name: string;
	input: {
		volume_l: string;
		price_entry: 'total' | 'unit';
		pump_total?: string;
		pump_price_per_l?: string;
		coupon_per_l?: string;
		paid_entry?: 'calculated' | 'typed';
		paid_total?: string;
		currency_decimals: number;
	};
	expected?: Record<string, string>;
	errors?: { field: string; code: string }[];
}

const vectors: { cases: Case[] } = JSON.parse(
	readFileSync(new URL('../../../../testdata/calc/pricing.json', import.meta.url), 'utf8')
);

function run({ input }: Case) {
	const price: PriceEntry =
		input.price_entry === 'total'
			? { kind: 'total', value: dec(input.pump_total!) }
			: { kind: 'unit', value: dec(input.pump_price_per_l!) };
	const paid: PaidEntry =
		input.paid_entry === 'typed'
			? { kind: 'typed', value: dec(input.paid_total!) }
			: { kind: 'calculated' };
	const result = computePricing({
		volumeL: dec(input.volume_l),
		price,
		couponPerL: input.coupon_per_l === undefined ? null : dec(input.coupon_per_l),
		paid,
		currencyDecimals: input.currency_decimals
	});
	if (!result.ok) return { errors: result.errors };
	const v = result.value;
	return {
		expected: {
			pump_total: formatDecimal(v.pumpTotal),
			pump_price_per_l: formatDecimal(v.pumpPricePerL),
			paid_total: formatDecimal(v.paidTotal),
			paid_price_per_l: formatDecimal(v.paidPricePerL)
		}
	};
}

describe('pricing vectors (testdata/calc/pricing.json)', () => {
	it('has at least the 11 cases of table P', () => {
		expect(vectors.cases.length).toBeGreaterThanOrEqual(11);
	});

	for (const vector of vectors.cases) {
		it(`${vector.id}: ${vector.name}`, () => {
			const want = vector.expected ? { expected: vector.expected } : { errors: vector.errors };
			expect(run(vector)).toEqual(want);
		});
	}
});

describe('pricing steps', () => {
	it('rounds the amount paid once, at the end', () => {
		expect(formatDecimal(paidTotalWithCoupon(dec('70.00'), dec('40.30'), dec('0.05'), 2))).toBe(
			'67.99'
		);
	});

	it('refuses currency decimals outside 0 to 3', () => {
		const result = computePricing({
			volumeL: dec('1'),
			price: { kind: 'total', value: dec('1') },
			couponPerL: null,
			paid: { kind: 'calculated' },
			currencyDecimals: 4
		});
		expect(result).toEqual({
			ok: false,
			errors: [{ field: 'currency_decimals', code: 'out_of_range' }]
		});
	});
});
