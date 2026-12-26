import { describe, expect, it } from 'vitest';
import { doneWithout } from './done.ts';
import {
	checkPlan,
	emptyPlan,
	hasDetails,
	isTouched,
	mergePlan,
	valuesOfPlan,
	type PlanValues
} from './form.ts';
import { somePlan } from './testing.ts';

const task = (over: Partial<PlanValues>): PlanValues => ({
	...emptyPlan('task', 'EUR', true),
	category: 'service',
	...over
});
const contract = (over: Partial<PlanValues>): PlanValues => ({
	...emptyPlan('contract', 'EUR', true),
	category: 'insurance',
	...over
});
const errorsOf = (values: PlanValues, kind: 'task' | 'contract' = 'task') =>
	checkPlan(values, { kind }).errors;

describe('the form of a date', () => {
	it('needs a kind, and a day or a reading', () => {
		expect(errorsOf(emptyPlan('task', 'EUR', true))).toEqual({
			category: 'required',
			due_date: 'required'
		});
		expect(errorsOf(task({ due_date: '2027-01-06' }))).toBeNull();
		expect(errorsOf(task({ due_km: '71.700' }))).toBeNull();
		// An edit of one that has nothing due need not change that.
		expect(checkPlan(task({}), { kind: 'task', idle: true }).errors).toBeNull();
	});

	it('sends only what is on the screen', () => {
		// The interval in kilometres is gone with its reading, and so is the payment by itself.
		const { body } = checkPlan(
			task({
				due_date: '2027-01-06',
				repeat_months: '24',
				repeat_km: '15000',
				lead_km: '500',
				auto_log: true,
				provider: 'left over'
			}),
			{ kind: 'task' }
		);
		expect(body).toMatchObject({
			due_date: '2027-01-06',
			repeat_months: 24,
			due_km: null,
			repeat_km: null,
			lead_km: null,
			auto_log: false,
			provider: null,
			repeat_from: 'done'
		});
	});

	it('counts a fee from its day, a service from when it was done, unless chosen', () => {
		const from = (over: Partial<PlanValues>) =>
			checkPlan(task({ due_date: '2027-01-06', ...over }), { kind: 'task' }).body?.repeat_from;
		expect(from({})).toBe('done');
		expect(from({ category: 'toll' })).toBe('schedule');
		expect(from({ category: 'toll', repeat_from: 'done' })).toBe('done');
		// The server refuses anything else then.
		expect(from({ repeat_from: 'done', auto_log: true, amount: '40' })).toBe('schedule');
	});

	it('refuses numbers that are none, or out of range', () => {
		expect(
			errorsOf(
				task({
					due_date: '2027-01-06',
					due_km: '71700',
					repeat_months: '0',
					repeat_km: '0',
					lead_days: '367',
					amount: '1.200'
				})
			)
		).toEqual({
			repeat_months: 'out_of_range',
			repeat_km: 'out_of_range',
			lead_days: 'out_of_range',
			amount: 'too_many_decimals'
		});
		expect(errorsOf(task({ due_date: '2027-01-06', repeat_months: '1,5' }))).toEqual({
			repeat_months: 'invalid_number'
		});
	});
});

describe('the form of a contract', () => {
	it('needs no payment, and starts as the owner’s own', () => {
		const { body } = checkPlan(contract({ term_end: '2027-12-31', notice_months: '3' }), {
			kind: 'contract'
		});
		expect(body).toMatchObject({
			term_end: '2027-12-31',
			notice_months: 3,
			due_date: null,
			repeat_from: 'schedule',
			owner_only: true
		});
		expect(emptyPlan('contract', 'EUR', false).owner_only).toBe(false);
		expect(emptyPlan('task', 'EUR', true).owner_only).toBe(false);
	});

	it('has no notice without an end, and no end before its start', () => {
		const { body } = checkPlan(contract({ notice_months: '3', renew_months: '12' }), {
			kind: 'contract'
		});
		expect(body).toMatchObject({ notice_months: null, renew_months: null });
		expect(
			errorsOf(contract({ term_start: '2027-01-01', term_end: '2026-01-01' }), 'contract')
		).toEqual({ term_end: 'out_of_range' });
	});
});

describe('editing', () => {
	const stored = somePlan({
		title: 'Service',
		amount: '340.00',
		currency: 'EUR',
		lead_days: 14
	});
	const base = valuesOfPlan(stored, 'EUR');

	it('starts untouched, and unfolds what is filled in', () => {
		expect(isTouched(base, valuesOfPlan(stored, 'EUR'))).toBe(false);
		expect(hasDetails('task', base, emptyPlan('task', 'EUR', true))).toBe(true);
		const plain = emptyPlan('task', 'EUR', true);
		expect(hasDetails('task', plain, plain)).toBe(false);
	});

	it('after a conflict keeps what was typed and takes what changed elsewhere', () => {
		const merged = mergePlan(
			base,
			{ ...base, title: 'Großer Service' },
			{ ...base, title: 'Ölwechsel', due_date: '2027-07-01' }
		);
		expect(merged.values).toMatchObject({ title: 'Großer Service', due_date: '2027-07-01' });
		expect([merged.kept, merged.taken, merged.same]).toEqual([['title'], ['due'], false]);
		// The same meaning, written another way: an earlier attempt arrived.
		expect(mergePlan(base, { ...base, amount: '340' }, { ...base, amount: '340,00' }).same).toBe(
			true
		);
	});
});

describe('done without a cost', () => {
	it('names the plan as it was seen, and nothing of one that only the owner knows', () => {
		const now = new Date();
		const plan = somePlan({ title: 'Service', version: 4 });
		expect(doneWithout(plan, now)).toMatchObject({
			amount: null,
			category: 'service',
			title: 'Service',
			completes: { plan_id: plan.id, version: 4 }
		});
		const own = doneWithout({ ...plan, owner_only: true, provider: 'Somebody' }, now);
		expect(own).toMatchObject({ title: null, vendor: null });
	});
});
