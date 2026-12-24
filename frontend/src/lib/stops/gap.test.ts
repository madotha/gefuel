import { describe, expect, it } from 'vitest';
import { formatDecimal } from '#lib/calc/index.ts';
import { timelineOf } from '#lib/offline/provisional.ts';
import type { Known } from './consumption.ts';
import { gapBefore, typedGap } from './gap.ts';
import { typed } from './samples.ts';

type Made = Parameters<typeof timelineOf>[0];

const at = (day: number) =>
	`2026-${day > 30 ? '12' : '11'}-${String(day > 30 ? day - 30 : day).padStart(2, '0')}T08:00:00+01:00`;
const stop = (
	day: number,
	odometer_km: string | null,
	volume_l: string,
	more: Partial<Made> = {}
) =>
	timelineOf({
		id: `stop-${day}`,
		occurred_at: at(day),
		odometer_km,
		volume_l,
		is_full: true,
		...more
	});

/** Six full tanks, 600 km apart: 7, 6.5, 7.5, 7, 7 L/100 km. The last one stands at 13000 km. */
const usual = [
	stop(1, '10000', '40'),
	stop(5, '10600', '42'),
	stop(9, '11200', '39'),
	stop(13, '11800', '45'),
	stop(17, '12400', '42'),
	stop(21, '13000', '42')
];
const known = (stops = usual, more: Partial<Known> = {}): Known => ({
	stops,
	until: null,
	unsure: [],
	...more
});

const ask = (
	next: ReturnType<typeof stop>,
	of: Known | null = known(),
	tank: string | null = null
) => {
	const gap = gapBefore(next, of, tank);
	return (
		gap &&
		[
			gap.kind,
			...(gap.kind === 'tank' ? [gap.km] : [gap.value, gap.usual]).map(formatDecimal)
		].join(' ')
	);
};

describe('a stop that seems to be missing', () => {
	it('asks when the consumption is far below the usual one', () => {
		// One usual stop forgotten: half of the litres.
		expect(ask(stop(29, '14200', '42'))).toBe('consumption 3.50 7.00');
		// 0.65 x 7.00 = 4.55
		expect(ask(stop(29, '14000', '45.4'))).toBe('consumption 4.54 7.00');
		expect(ask(stop(29, '14000', '45.5'))).toBeNull();
		// A long way on the motorway.
		expect(ask(stop(29, '13800', '43'))).toBeNull();
	});

	it('not for a vehicle that has used as little twice before, such as a hybrid', () => {
		// Once may be a stop that was forgotten and never marked.
		const once = [...usual, stop(23, '14000', '38')];
		expect(ask(stop(29, '15000', '39'), known(once))).toMatch(/^consumption 3\.90/);
		const hybrid = [...once, stop(25, '15000', '38')];
		expect(ask(stop(29, '16000', '39'), known(hybrid))).toBeNull();
		expect(ask(stop(29, '16000', '37'), known(hybrid))).toMatch(/^consumption 3\.70/);
	});

	it('asks when it is further than one tank brings, if the size of the tank is known', () => {
		// 50 L at 7.0 L/100 km are 714 km, and 40 % more are 1000 km.
		const far = (km: string, tank: string | null) =>
			ask(stop(29, km, '20', { is_full: false }), known(), tank);
		expect(far('14000', '50')).toBeNull();
		expect(far('14001', '50')).toBe('tank 1001');
		expect(far('14001', null)).toBeNull();
		// More went in once than the size typed for the tank.
		expect(far('14001', '30')).toBe('tank 1001');
		expect(far('13890', '30')).toBeNull();
	});

	it('needs five measured stretches', () => {
		expect(ask(stop(29, '14200', '42'), known(usual.slice(1)))).toBeNull();
		const broken = usual.map((each, index) =>
			index === 3 ? { ...each, missedPrevious: true } : each
		);
		expect(ask(stop(29, '14200', '42'), known(broken))).toBeNull();
	});

	it('says nothing after a partial fill, without a reading, or when it is rather a wrong digit', () => {
		const partial = [...usual, stop(25, '13300', '20', { is_full: false })];
		expect(ask(stop(29, '14600', '42'), known(partial))).toBeNull();
		const unread = [...usual, stop(25, null, '20')];
		expect(ask(stop(29, '14600', '42'), known(unread))).toBeNull();
		expect(ask(stop(29, null, '42'))).toBeNull();
		expect(ask(stop(29, '13000', '42'))).toBeNull();
		expect(ask(stop(29, '18000', '42'))).toMatch(/^consumption/);
		expect(ask(stop(29, '18001', '42'))).toBeNull();
	});

	it('says nothing as long as a stop between may be unknown', () => {
		const next = stop(29, '14200', '42');
		expect(ask(next, null)).toBeNull();
		expect(ask(next, known(usual, { unsure: [at(25)] }))).toBeNull();
		expect(ask(next, known(usual, { unsure: [at(20)] }))).not.toBeNull();
		expect(ask(next, known(usual, { until: at(28) }))).toBeNull();
	});

	it('compares what is typed, and a stored stop not with itself', () => {
		const values = typed({ occurred_at: '2026-12-22T10:00', odometer_km: '14200' });
		expect(typedGap(values, known(), null, '')?.kind).toBe('consumption');
		expect(typedGap(values, known(), null, 'stop-21')).toBeNull();
		expect(typedGap({ ...values, odometer_unknown: true }, known(), null, '')).toBeNull();
	});
});
