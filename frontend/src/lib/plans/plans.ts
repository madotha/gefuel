import type { CostCategory, OdometerEstimate, Plan } from '#lib/api/client.ts';
import { categoryName } from '#lib/costs/categories.ts';
import { addMonths } from './dates.ts';

/** What the app shows of the plans of a vehicle: which ones, and where. What is due and since when, the server says. */

/** What it is called: its title, else its kind. */
export const planTitle = (plan: { title?: string | null; category: string }): string =>
	plan.title ?? categoryName(plan.category);

export const isEnded = (plan: Pick<Plan, 'state'>): boolean => plan.state === 'ended';

/** It is overdue, due, or inside the time in which the person wants to know of it. */
export const isPressing = ({ state }: Pick<Plan, 'state'>): boolean =>
	state === 'overdue' || state === 'due' || state === 'soon';

/** Something is left to do, so it can be done. */
export const canBeDone = (plan: Plan): boolean =>
	!isEnded(plan) && (plan.due_date != null || plan.due_km != null);

/** The app enters the next payment itself, and nothing has gone wrong with it. */
export const entersItself = (plan: Plan): boolean => plan.auto_log && plan.due_state === 'later';

/** Put off by this person, until a day that is still to come. */
export const isPutOff = (plan: Plan, today: string): boolean =>
	plan.snoozed_until != null && plan.snoozed_until > today;

/** The list "dates": everything open that has to be done, and a contract while something about it is pressing. */
export const datesOf = (plans: readonly Plan[]): Plan[] =>
	plans.filter((plan) => !isEnded(plan) && (plan.kind === 'task' || isPressing(plan)));

export const contractsOf = (plans: readonly Plan[]): Plan[] =>
	plans.filter((plan) => plan.kind === 'contract');

const urgency = { overdue: 0, due: 1, soon: 2, later: 3, ended: 4 } as const;

/** For the overview: what is pressing, the most urgent first, without what this person has put off. */
export const pressingOf = (plans: readonly Plan[], today: string): Plan[] =>
	plans
		.filter((plan) => isPressing(plan) && !isPutOff(plan, today))
		.toSorted((a, b) => urgency[a.state] - urgency[b.state]);

/** The plans a new cost may complete: of its kind, or the one that is chosen already. */
export const completable = (
	plans: readonly Plan[],
	category: CostCategory | '',
	chosen: string
): Plan[] =>
	plans.filter(
		(plan) =>
			canBeDone(plan) && (plan.id === chosen || (plan.category === category && !entersItself(plan)))
	);

/** Whether the notice deadline of a contract matters more now than its next payment. */
export function noticeFirst(plan: Plan): boolean {
	if (plan.notice_deadline == null || plan.notice_state == null) return false;
	if (plan.notice_state === 'ended') return false;
	const [notice, due] = [urgency[plan.notice_state], urgency[plan.due_state]];
	return notice === due
		? plan.due_date == null || plan.notice_deadline <= plan.due_date
		: notice < due;
}

/** The kilometres that are left, as far as anybody knows. Negative or 0: reached. Null: no reading yet. */
export function kmLeft(
	dueKm: string,
	odometer: OdometerEstimate | null | undefined
): { km: number; estimated: boolean; reached: boolean } | null {
	if (!odometer) return null;
	return {
		km: Math.round(Number(dueKm) - Number(odometer.today_km)),
		estimated: odometer.estimated,
		// Only a reading says so for sure.
		reached: Number(odometer.last_km) >= Number(dueKm)
	};
}

/** The last day to give notice, as the server works it out: the end of the term less the months. */
export const deadlineOf = (termEnd: string, months: number): string | null =>
	addMonths(termEnd, -months);
