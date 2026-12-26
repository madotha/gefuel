import { api, failureOf, type Cost, type CreateCost, type Plan } from '#lib/api/client.ts';
import { reloadEntries, UNDO_MS } from '#lib/history/remove.ts';
import { inbox } from '#lib/inbox/inbox.svelte.ts';
import { m } from '#lib/paraglide/messages.js';
import { localTime, withOffset } from '#lib/stops/form.ts';
import { toast } from '#lib/toast.svelte.ts';
import { localDate } from '#lib/dashboard/view.ts';
import { uuidv7 } from '#lib/uuid.ts';
import { planFailure } from './answers.ts';
import { planTitle } from './plans.ts';
import { nextText } from './texts.ts';

/** Doing a plan, and undoing it. The cost that completes it is what is stored; deleting that cost opens the plan again. */

/** What everybody sees who sees the vehicle: nothing of a plan that only the owner knows of. */
export const sharedNames = (plan: Plan) =>
	plan.owner_only
		? { title: null, vendor: null }
		: { title: plan.title ?? null, vendor: plan.provider ?? null };

/** Done without a cost. Sent again it must be the very same, so it is made once per plan and version. */
export const doneWithout = (plan: Plan, now: Date): CreateCost => ({
	id: uuidv7(),
	occurred_at: withOffset(localTime(now)) ?? now.toISOString(),
	category: plan.category,
	...sharedNames(plan),
	amount: null,
	completes: { plan_id: plan.id, version: plan.version }
});

/** Everything that shows plans, costs or the number on the bell is loaded again. */
export async function plansChanged(): Promise<void> {
	inbox.changed();
	await reloadEntries();
}

/** Says that it is done and what comes next, with the way back. */
export function sayDone(vehicle: string, plan: Plan, cost: Cost): void {
	const today = localDate();
	// The next one was worked out for today; for another day the list says it.
	const next = cost.local_date === today ? nextText(plan.next_if_done_today, today) : '';
	toast.show({
		text: [m.plan_done_saved({ what: planTitle(plan) }), next].filter(Boolean).join(' '),
		action: { label: m.action_undo(), run: () => undo(vehicle, cost.id) },
		ms: UNDO_MS
	});
}

async function undo(vehicle: string, cost: string): Promise<void> {
	try {
		await api.deleteCost(vehicle, cost);
		toast.show({ text: m.plan_open_again() });
	} catch (caught) {
		const failure = failureOf(caught);
		// Deleted already, here or elsewhere: it is what was asked for.
		if (failure.kind === 'problem' && failure.code === 'not_found')
			toast.show({ text: m.plan_open_again() });
		else {
			toast.show({
				text: m.plan_undo_failed({ reason: planFailure(failure) }),
				action: { label: m.action_retry(), run: () => undo(vehicle, cost) },
				ms: UNDO_MS
			});
			return;
		}
	}
	await plansChanged();
}

/** The plan is deleted; the message brings it back. */
export function offerPlan(vehicle: string, plan: Plan): void {
	toast.show({
		text: m.plan_deleted({ what: planTitle(plan) }),
		action: { label: m.action_undo(), run: () => restore(vehicle, plan) },
		ms: UNDO_MS
	});
}

async function restore(vehicle: string, plan: Plan): Promise<void> {
	try {
		await api.restorePlan(vehicle, plan.id);
		toast.show({ text: m.plan_restored({ what: planTitle(plan) }) });
	} catch (caught) {
		const failure = failureOf(caught);
		if (failure.kind === 'problem' && failure.code === 'not_found')
			toast.show({ text: m.plan_undo_gone(), ms: UNDO_MS });
		else {
			toast.show({
				text: m.plan_restore_failed({ reason: planFailure(failure) }),
				action: { label: m.action_retry(), run: () => restore(vehicle, plan) },
				ms: UNDO_MS
			});
			return;
		}
	}
	await plansChanged();
}
