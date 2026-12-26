import { describe, expect, it } from 'vitest';
import type { Cost } from '#lib/api/client.ts';
import {
	checkCost,
	costEditBody,
	emptyCost,
	hasDetails,
	inVehicleCurrency,
	mergeCost,
	valuesOfCost,
	type CostValues
} from './form.ts';

const now = new Date(2026, 11, 16, 18, 5);
const context = { vehicleCurrency: 'CHF', now };
const typed = (over: Partial<CostValues> = {}): CostValues => ({
	...emptyCost('CHF', now),
	amount: '340',
	category: 'service',
	...over
});
const errors = (over: Partial<CostValues>) => checkCost(typed(over), context).errors;

const stored: Cost = {
	id: 'c1',
	occurred_at: '2026-12-01T09:30:15+02:00',
	local_date: '2026-12-01',
	category: 'part',
	title: 'Winterreifen',
	vendor: null,
	amount: '520.00',
	currency: 'EUR',
	fx_rate: '0.95',
	fx_source: 'ecb',
	fx_rate_date: '2026-11-30',
	amount_vehicle: '494.00',
	odometer_km: '70512',
	odometer_fits: true,
	tags: ['a, b'],
	note: null,
	automatic: false,
	version: 3,
	created_at: '2026-12-01T09:30:15+02:00',
	updated_at: '2026-12-01T09:30:15+02:00'
};

describe('the form of a cost', () => {
	it('needs an amount and a kind, and takes the time of entry', () => {
		const { body } = checkCost(typed(), context);
		expect(body).toMatchObject({
			amount: '340',
			category: 'service',
			currency: 'CHF',
			title: null
		});
		expect(body?.occurred_at).toMatch(/^2026-12-16T18:05:00[+-]\d\d:\d\d$/);
		expect(checkCost(typed({ date: '2026-03-02' }), context).body?.occurred_at).toMatch(
			/^2026-03-02T18:05/
		);
		expect(errors({ category: '' })).toEqual({ category: 'required' });
	});

	it('takes an empty amount as "none recorded", without a rate', () => {
		const { body } = checkCost(typed({ amount: ' ', currency: 'eur', fx_rate: '0.9' }), context);
		expect(body).toMatchObject({ amount: null, fx_rate: null });
		expect(errors({ amount: '', currency: 'EUR', fx_rate: '0' })).toBeNull();
		expect(checkCost(typed({ amount: '0' }), context).body?.amount).toBe('0');
		expect(checkCost(typed({ amount: '1.200,50' }), context).body?.amount).toBe('1200.50');
	});

	it.each([
		[{ amount: '1.005' }, { amount: 'too_many_decimals' }],
		[{ amount: '1.200' }, { amount: 'too_many_decimals' }],
		[{ amount: '1000000000' }, { amount: 'too_large' }],
		[{ date: '' }, { date: 'required' }],
		[{ date: '2026-12-20' }, { date: 'out_of_range' }],
		[{ odometer_km: '70512.25' }, { odometer_km: 'too_many_decimals' }],
		// The distance in place of the reading at which it ends.
		[{ odometer_km: '70512', warranty_km: '30000' }, { warranty_km: 'not_above_odometer' }],
		[{ odometer_km: '70512', warranty_km: '70512' }, { warranty_km: 'not_above_odometer' }],
		[{ warranty_until: '2026-12-15' }, { warranty_until: 'before_date' }],
		[{ period_from: '2027-01-01', period_until: '2026-12-31' }, { period_until: 'before_start' }]
	] as [Partial<CostValues>, Record<string, string>][])('refuses %j', (over, expected) => {
		expect(errors(over)).toEqual(expected);
	});

	it('sends the same instant again while the date stays', () => {
		const exactAt = '2026-12-16T07:00:31+01:00';
		const same = checkCost(typed(), { ...context, exactAt });
		expect(same.body?.occurred_at).toBe(exactAt);
		const moved = checkCost(typed({ date: '2026-12-15' }), { ...context, exactAt });
		expect(moved.body?.occurred_at).toMatch(/^2026-12-15T07:00:00/);
	});

	it('opens "more details" when something is in it', () => {
		expect(hasDetails(typed(), 'CHF')).toBe(false);
		expect(hasDetails(typed({ currency: 'EUR' }), 'CHF')).toBe(true);
		expect(hasDetails(typed({ note: 'x' }), 'CHF')).toBe(true);
	});

	it('shows the amount in the currency of the vehicle', () => {
		expect(inVehicleCurrency(typed({ amount: '10' }), '0.955', 'CHF')).toBe('9.55');
		expect(inVehicleCurrency(typed({ amount: '' }), '0.955', 'CHF')).toBeNull();
	});
});

describe('editing a cost', () => {
	const start = valuesOfCost(stored, 'CHF');
	const edit = (over: Partial<CostValues>) => {
		const values = { ...start, ...over };
		const { body } = checkCost(values, { ...context, exactAt: stored.occurred_at });
		if (body === null) throw new Error('refused');
		return costEditBody(body, values, stored, 'CHF');
	};

	it('changes nothing that was not touched', () => {
		const body = edit({});
		expect(body).toMatchObject({
			version: 3,
			occurred_at: stored.occurred_at,
			amount: '520',
			odometer_km: '70512',
			// One tag with a comma in it stays one.
			tags: ['a, b']
		});
		// Left out: the cost keeps its rate and where it came from.
		expect(body).not.toHaveProperty('fx_rate');
		expect(body).not.toHaveProperty('refresh_fx_rate');
	});

	it('sends a typed rate, and asks for the automatic one', () => {
		expect(edit({ fx_rate: '0,9' })).toMatchObject({ fx_rate: '0.9' });
		expect(edit({ fx_refresh: true })).toMatchObject({ refresh_fx_rate: true });
	});

	it('names what both changed and takes over what only the other one did', () => {
		const current = valuesOfCost(
			{ ...stored, title: 'Sommerreifen', amount: '500.00', vendor: 'Garage' },
			'CHF'
		);
		const merged = mergeCost(start, { ...start, title: 'Alle Reifen', amount: '520,0' }, current);
		expect(merged).toMatchObject({ kept: ['title'], taken: ['amount', 'vendor'], same: false });
		expect(merged.values).toMatchObject({ title: 'Alle Reifen', amount: '500', vendor: 'Garage' });
		expect(mergeCost(start, { ...start, vendor: 'x' }, { ...start, vendor: ' x' }).same).toBe(true);
	});
});
