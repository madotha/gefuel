import { describe, expect, it } from 'vitest';
import type { OdometerEstimate, Plan } from '#lib/api/client.ts';
import { addDays, addMonths, daysUntil } from './dates.ts';
import {
	canBeDone,
	completable,
	contractsOf,
	datesOf,
	deadlineOf,
	entersItself,
	noticeFirst,
	pressingOf
} from './plans.ts';
import { nextText, repeatText, whenPill, whenText } from './texts.ts';
import { somePlan } from './testing.ts';
import { zoneToTell } from './zone.ts';

const today = '2026-12-26';
const odometer = (over: Partial<OdometerEstimate> = {}): OdometerEstimate => ({
	estimated: true,
	last_date: '2026-12-20',
	last_km: '70500',
	today_km: '70900',
	...over
});
const ids = (plans: Plan[]) => plans.map(({ id }) => id);

describe('days', () => {
	it('count across months and years', () => {
		expect(daysUntil('2027-01-06', today)).toBe(11);
		expect(daysUntil('2026-12-20', today)).toBe(-6);
		expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
	});
	it.each([
		['2027-01-31', 1, '2027-02-28'],
		['2028-01-31', 1, '2028-02-29'],
		['2027-12-31', -3, '2027-09-30'],
		['2027-01-15', -2, '2026-11-15'],
		['nothing', 1, null]
	])('%s and %i months', (day, months, expected) => {
		expect(addMonths(day, months)).toBe(expected);
	});
	it('the notice deadline is the end of the term less the months', () => {
		expect(deadlineOf('2027-12-31', 3)).toBe('2027-09-30');
		expect(deadlineOf('2027-12-31', 0)).toBe('2027-12-31');
	});
});

describe('which plans are shown where', () => {
	const service = somePlan({ id: 'service', state: 'soon' });
	const late = somePlan({ id: 'late', state: 'overdue' });
	const far = somePlan({ id: 'far' });
	const done = somePlan({ id: 'done', state: 'ended', due_date: null });
	const contract = somePlan({ id: 'contract', kind: 'contract' });
	const notice = somePlan({ id: 'notice', kind: 'contract', state: 'due' });
	const all = [service, late, far, done, contract, notice];

	it('dates: everything open to do, and a contract only while it presses', () => {
		expect(ids(datesOf(all))).toEqual(['service', 'late', 'far', 'notice']);
		expect(ids(contractsOf(all))).toEqual(['contract', 'notice']);
	});

	it('the overview: what presses, the most urgent first, nothing that was put off', () => {
		expect(ids(pressingOf(all, today))).toEqual(['late', 'notice', 'service']);
		const putOff = { ...late, snoozed_until: '2026-12-27' };
		expect(pressingOf([putOff], today)).toEqual([]);
		expect(pressingOf([{ ...putOff, snoozed_until: today }], today)).toHaveLength(1);
	});

	it('a cost may complete the open plans of its kind, and the one that is chosen', () => {
		expect(ids(completable([service, done], 'service', ''))).toEqual(['service']);
		expect(completable([service], 'repair', '')).toEqual([]);
		expect(completable([service], '', '')).toEqual([]);
		expect(ids(completable([service], 'repair', 'service'))).toEqual(['service']);
		// The app enters this payment itself.
		const own = somePlan({ auto_log: true });
		expect(entersItself(own)).toBe(true);
		expect(completable([own], 'service', '')).toEqual([]);
		// It could not: then somebody has to.
		expect(completable([{ ...own, due_state: 'due' }], 'service', '')).toHaveLength(1);
	});

	it('nothing due: nothing to be done', () => {
		expect(canBeDone(far)).toBe(true);
		expect(canBeDone(done)).toBe(false);
		expect(canBeDone(somePlan({ kind: 'contract', due_date: null }))).toBe(false);
	});
});

describe('when it is due, in words', () => {
	const pill = (over: Partial<Plan>, now: OdometerEstimate | null = odometer()) =>
		whenPill(somePlan(over), now, today);
	const line = (over: Partial<Plan>, now: OdometerEstimate | null = odometer()) =>
		whenText(somePlan(over), now, today);
	const byKm = { due_date: null, due_km: '71700' };

	it('by date', () => {
		expect(pill({ due_date: '2027-01-06', due_state: 'soon' })).toEqual({
			kind: 'soon',
			text: 'in 11 Tagen'
		});
		expect(pill({ due_date: today, due_state: 'due' })?.text).toBe('heute');
		expect(pill({ due_date: '2026-12-25', due_state: 'overdue' })).toEqual({
			kind: 'attention',
			text: 'seit gestern'
		});
		expect(pill({ due_date: '2026-12-20', due_state: 'overdue' })?.text).toBe('seit 6 Tagen');
		expect(line({ due_date: '2026-12-20' })).toMatch(/^war fällig am 20\. Dez/);
		// Another year is named.
		expect(line({ due_date: '2027-01-06', repeat_months: 24 })).toMatch(
			/^6\. Jan\.? 2027 · alle 2 Jahre$/
		);
	});

	it('by kilometres: an estimate says so, and only a reading is sure', () => {
		expect(line(byKm)).toMatch(/^bei 71.?700 km · noch ca\. 800 km$/);
		expect(line(byKm, odometer({ estimated: false, today_km: '70500' }))).toMatch(
			/noch höchstens 1.?200 km$/
		);
		expect(line(byKm, odometer({ today_km: '71800' }))).toContain('ca. jetzt erreicht');
		expect(line(byKm, odometer({ last_km: '71700', today_km: '71800' }))).toMatch(/· erreicht$/);
		expect(line(byKm, null)).toMatch(/^bei 71.?700 km$/);
		expect(pill({ ...byKm, estimated_due_date: '2027-02-10' })?.text).toMatch(/^ca\. Feb\.? 2027$/);
		expect(pill(byKm, null)).toBeNull();
		expect(pill({ ...byKm, due_state: 'overdue' }, odometer({ last_km: '72000' }))).toEqual({
			kind: 'attention',
			text: 'überfällig'
		});
	});

	it('with both, whichever comes first', () => {
		const both = { due_date: '2027-06-01', due_km: '71700' };
		expect(line(both)).toMatch(/ oder bei 71.?700 km$/);
		expect(pill({ ...both, estimated_due_date: '2027-02-10' })?.text).toContain('ca. Feb');
		// The date stands in the line.
		expect(pill({ ...both, estimated_due_date: '2027-08-10' })).toBeNull();
	});

	it('a contract: the notice deadline or the payment, whichever matters more', () => {
		const contract = {
			kind: 'contract' as const,
			due_date: '2027-01-01',
			notice_deadline: '2027-01-05',
			notice_state: 'due' as const
		};
		expect(noticeFirst(somePlan(contract))).toBe(true);
		expect(noticeFirst(somePlan({ ...contract, notice_state: 'later' }))).toBe(false);
		expect(pill(contract)?.text).toBe('in 10 Tagen');
		expect(line(contract)).toMatch(/^kündbar bis 5\. Jan.* · Zahlung: 1\. Jan/);
		// The deadline has passed: nothing more is said of it.
		expect(line({ ...contract, notice_deadline: '2026-12-01', notice_state: 'ended' })).toMatch(
			/^Zahlung: /
		);
	});

	it('how often, and what comes next', () => {
		expect(repeatText(somePlan({ repeat_months: 1 }))).toBe('jeden Monat');
		expect(repeatText(somePlan({ repeat_months: 12, repeat_km: '15000' }))).toMatch(
			/^jedes Jahr oder alle 15.?000 km$/
		);
		expect(repeatText(somePlan({}))).toBeNull();
		expect(nextText({ ends: true }, today)).toBe('Damit ist es abgeschlossen.');
		expect(nextText({ ends: false, due_date: '2028-12-26' }, today)).toMatch(/26\. Dez\.? 2028/);
		expect(nextText(null, today)).toBe('');
	});
});

it('the time zone is told only when the account has none or another one', () => {
	expect(zoneToTell(null, 'Europe/Vienna')).toBe('Europe/Vienna');
	expect(zoneToTell('Europe/Vienna', 'Asia/Tokyo')).toBe('Asia/Tokyo');
	expect(zoneToTell('Europe/Vienna', 'Europe/Vienna')).toBeNull();
	expect(zoneToTell('Europe/Vienna', null)).toBeNull();
});
