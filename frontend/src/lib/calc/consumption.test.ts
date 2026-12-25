// Runs the shared consumption vectors in testdata/calc/consumption.json, and the property test
// that the order stops come in never changes a result. The Rust crate does the same
// (backend/crates/calc/tests/consumption_vectors.rs).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
	type ConsumptionStop,
	type FullAtPurchase,
	periodSummary,
	segments,
	sortStops,
	stopConsumptions
} from './consumption.ts';
import { type Decimal, dec, formatDecimal } from './decimal.ts';

interface StopInput {
	id: string;
	occurred_at: string;
	local_date: string;
	odometer_km: string | null;
	is_full: boolean;
	missed_previous?: boolean;
	volume_l: string;
	/** In the stop's currency: deliberately not passed on. */
	paid_total?: string;
	paid_total_vehicle: string;
}

interface Case {
	id: string;
	name: string;
	purchase?: { date: string | null; odometer_km: string };
	stops: StopInput[];
	expected: unknown;
	periods?: { from: string | null; to: string | null; expected: unknown }[];
}

const vectors: { cases: Case[] } = JSON.parse(
	readFileSync(new URL('../../../../testdata/calc/consumption.json', import.meta.url), 'utf8')
);

const toStop = (s: StopInput): ConsumptionStop => ({
	id: s.id,
	occurredAt: s.occurred_at,
	localDate: s.local_date,
	odometerKm: s.odometer_km === null ? null : dec(s.odometer_km),
	isFull: s.is_full,
	missedPrevious: s.missed_previous ?? false,
	volumeL: dec(s.volume_l),
	paidTotalVehicle: dec(s.paid_total_vehicle)
});

const purchaseOf = ({ purchase }: Case): FullAtPurchase | null =>
	purchase ? { date: purchase.date, odometerKm: dec(purchase.odometer_km) } : null;

const opt = (value: Decimal | null): string | null =>
	value === null ? null : formatDecimal(value);

/** Segments and per-stop values in the shape of `expected`. */
function run(stops: ConsumptionStop[], purchase: FullAtPurchase | null) {
	return {
		segments: segments(stops, purchase).map((s) => ({
			start: s.startId,
			end: s.endId,
			end_local_date: s.endLocalDate,
			distance_km: formatDecimal(s.distanceKm),
			volume_l: formatDecimal(s.volumeL),
			cost_vehicle: formatDecimal(s.costVehicle),
			void: s.void,
			l_per_100km: opt(s.lPer100Km),
			cost_per_100km: opt(s.costPer100Km)
		})),
		stops: stopConsumptions(stops, purchase).map((r) => ({
			id: r.id,
			consumption:
				r.consumption === null || r.consumption === 'void'
					? r.consumption
					: formatDecimal(r.consumption)
		}))
	};
}

function summary(
	stops: ConsumptionStop[],
	from: string | null,
	to: string | null,
	purchase: FullAtPurchase | null
) {
	const s = periodSummary(stops, from, to, purchase);
	return {
		stop_count: s.stopCount,
		volume_l: formatDecimal(s.volumeL),
		cost_vehicle: formatDecimal(s.costVehicle),
		segment_count: s.segmentCount,
		distance_km: formatDecimal(s.distanceKm),
		segment_volume_l: formatDecimal(s.segmentVolumeL),
		segment_cost_vehicle: formatDecimal(s.segmentCostVehicle),
		l_per_100km: opt(s.lPer100Km),
		cost_per_100km: opt(s.costPer100Km)
	};
}

const addDays = (date: string, days: number): string =>
	new Date(Date.parse(`${date}T00:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10);

/** Everything the functions return, for comparing orders. */
function everything(stops: ConsumptionStop[], purchase: FullAtPurchase | null) {
	const dates = stops.map((s) => s.localDate).sort();
	const all: Record<string, unknown> = {
		...run(stops, purchase),
		summary: summary(stops, null, null, purchase)
	};
	if (dates.length > 0) {
		const middle = addDays(dates[0], 5);
		all.early = summary(stops, null, middle, purchase);
		all.late = summary(stops, addDays(middle, 1), null, purchase);
	}
	return all;
}

/** Mulberry32: a small deterministic generator, so a failure is reproducible. */
function rng(seed: number) {
	let state = seed >>> 0;
	const next = (): number => {
		state = (state + 0x6d2b79f5) >>> 0;
		let t = state;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return (t ^ (t >>> 14)) >>> 0;
	};
	return {
		below: (n: number): number => next() % n,
		shuffle<T>(items: T[]): T[] {
			const out = [...items];
			for (let i = out.length - 1; i > 0; i -= 1) {
				const j = next() % (i + 1);
				[out[i], out[j]] = [out[j], out[i]];
			}
			return out;
		}
	};
}

function permutations<T>(items: T[]): T[][] {
	if (items.length <= 1) return [items];
	return items.flatMap((item, i) =>
		permutations([...items.slice(0, i), ...items.slice(i + 1)]).map((rest) => [item, ...rest])
	);
}

function expectOrderFree(
	stops: ConsumptionStop[],
	random: ReturnType<typeof rng>,
	purchase: FullAtPurchase | null = null
): void {
	const want = everything(stops, purchase);
	const orders =
		stops.length <= 6
			? permutations(stops)
			: Array.from({ length: 200 }, () => random.shuffle(stops));
	for (const order of orders) {
		expect(everything(order, purchase), order.map((s) => s.id).join(',')).toEqual(want);
	}
}

describe('consumption vectors (testdata/calc/consumption.json)', () => {
	it('has every case of table C', () => {
		const ids = vectors.cases.map((c) => c.id);
		for (const id of [
			'C1',
			'C2',
			'C3a',
			'C3b',
			'C4',
			'C5',
			'C6',
			'C7a',
			'C7b',
			'C7c',
			'C8',
			'C9a',
			'C9b',
			'C9c',
			'C10',
			'C11',
			'C12',
			'C13',
			'C14',
			'C15a',
			'C16',
			'C17',
			'B1',
			'B2',
			'B3',
			'B4',
			'B5',
			'B6'
		]) {
			expect(ids).toContain(id);
		}
	});

	for (const vector of vectors.cases) {
		it(`${vector.id}: ${vector.name}`, () => {
			const stops = vector.stops.map(toStop);
			const purchase = purchaseOf(vector);
			expect(run(stops, purchase)).toEqual(vector.expected);
			for (const period of vector.periods ?? []) {
				const got = summary(stops, period.from, period.to, purchase);
				expect(got, `${period.from}..${period.to}`).toEqual(period.expected);
			}
		});
	}
});

describe('insertion order never changes a result', () => {
	it('for every vector, in every order (200 shuffles above 6 stops)', () => {
		const random = rng(1);
		for (const vector of vectors.cases) {
			expectOrderFree(vector.stops.map(toStop), random, purchaseOf(vector));
		}
	});

	it('for random stops with frequent ties', () => {
		const random = rng(2026);
		for (let round = 0; round < 150; round += 1) {
			const count = random.below(9);
			const stops = Array.from({ length: count }, (_, i): ConsumptionStop => {
				const day = 5 + random.below(6);
				const date = `2026-01-${String(day).padStart(2, '0')}`;
				const odometer = random.below(5);
				return {
					id: `r${random.below(1_000_000) * 100 + i}`,
					occurredAt: `${date}T08:00:00+01:00`,
					localDate: date,
					odometerKm: odometer === 0 ? null : dec(`${10000 + odometer * 300}.0`),
					isFull: random.below(4) !== 0,
					missedPrevious: random.below(6) === 0,
					volumeL: dec(`${5 + random.below(50)}.${String(random.below(1000)).padStart(3, '0')}`),
					paidTotalVehicle: dec(
						`${1 + random.below(100)}.${String(random.below(1000)).padStart(3, '0')}`
					)
				};
			});
			expectOrderFree(stops, random);
		}
	});

	it('sorts ties by odometer (unknown last), then id, and parses fractional seconds exactly', () => {
		const base = toStop(vectors.cases[0].stops[0]);
		const at = (occurredAt: string, id: string, odometer: string | null) => ({
			...base,
			id,
			occurredAt,
			odometerKm: odometer === null ? null : dec(odometer)
		});
		const sorted = sortStops([
			at('2026-01-05T08:00:00.000002+01:00', 'e', '1'),
			at('2026-01-05T07:00:00.000001Z', 'd', '1'),
			at('2026-01-05T08:00:00.000001+01:00', 'c', null),
			at('2026-01-05T08:00:00.000001+01:00', 'b', '2'),
			at('2026-01-05T08:00:00.000001+01:00', 'a', '2')
		]);
		expect(sorted.map((s) => s.id)).toEqual(['d', 'a', 'b', 'c', 'e']);
	});
});
