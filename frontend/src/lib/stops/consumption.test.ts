import { describe, expect, it } from 'vitest';
import { dec } from '#lib/calc/index.ts';
import { timelineOf } from '#lib/offline/provisional.ts';
import { typedConsumption, type Known } from './consumption.ts';
import { stop, typed } from './samples.ts';

const at = (day: string) => ({
	occurred_at: `2026-12-${day}T10:00:00+01:00`,
	id: `s${day}`,
	local_date: `2026-12-${day}`
});
const full = stop({ ...at('10'), odometer_km: '48000', volume_l: '40' });
const partial = stop({ ...at('15'), odometer_km: '48200', volume_l: '10', is_full: false });
const known = (more: Partial<Known> = {}, ...stops: (typeof full)[]): Known => ({
	stops: (stops.length > 0 ? stops : [full]).map(timelineOf),
	until: null,
	unsure: [],
	...more
});
// 30 L at 48'500 km on 22 December, if nothing else is said.
const values = (more = {}) => typed({ volume_l: '30', odometer_km: '48500', ...more });
const of = (more: object, what: Known | null = known()) =>
	typedConsumption(values(more), what, 'new');

describe('the consumption while typing', () => {
	it('counts from the last full tank, over partial fills', () => {
		expect(of({})).toBe('6.00');
		expect(of({}, known({}, partial, full))).toBe('8.00');
		// The price does not matter for it.
		expect(of({ pump_total: '' })).toBe('6.00');
	});

	it('is not there while something is missing', () => {
		for (const more of [
			{ volume_l: '' },
			{ volume_l: '0' },
			{ odometer_km: '' },
			{ odometer_km: '485' },
			{ odometer_unknown: true },
			{ is_full: false },
			{ missed_previous: true },
			{ occurred_at: '' }
		])
			expect(of(more), JSON.stringify(more)).toBeNull();
	});

	it('is never a guess when stops may be missing', () => {
		expect(of({}, null)).toBeNull();
		// No full tank among the loaded stops: there may be more before them.
		expect(of({}, known({}, partial))).toBeNull();
		// Moved behind the stop that was edited: what came after it is not known.
		expect(of({}, known({ until: '2026-12-20T10:00:00+01:00' }))).toBeNull();
		expect(of({}, known({ until: '2026-12-23T10:00:00+01:00' }))).toBe('6.00');
		// A stop on this device with wrong values lies in between; one before the full tank does not matter.
		expect(of({}, known({ unsure: ['2026-12-12T10:00:00+01:00'] }))).toBeNull();
		expect(of({}, known({ unsure: ['2026-12-02T10:00:00+01:00'] }))).toBe('6.00');
	});

	it('counts from a purchase with a full tank, when nothing older is missing', () => {
		const from = (what: Known) =>
			typedConsumption(values(), what, 'new', null, { date: null, odometerKm: dec('48000') });
		expect(from(known({ complete: true }, partial))).toBe('8.00');
		expect(from({ stops: [], until: null, unsure: [], complete: true })).toBe('6.00');
		expect(from(known({}, partial))).toBeNull();
		expect(of({}, known({ complete: true }, partial))).toBeNull();
	});

	it('leaves the stop itself out, and fits it in between others', () => {
		const itself = stop({ ...at('20'), id: 'new', odometer_km: '48400' });
		const later = stop({ ...at('28'), odometer_km: '49000' });
		expect(of({}, known({}, later, itself, full))).toBe('6.00');
		expect(of({ odometer_km: '49500' }, known({}, later, full))).toBeNull();
	});
});
