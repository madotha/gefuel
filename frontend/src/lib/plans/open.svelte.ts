import { page } from '$app/state';
import type { PlanKind } from '#lib/api/client.ts';
import { leaveThen } from '#lib/leave.ts';
import { pushState } from '#lib/step.ts';

/**
 * The sheet of a plan (PlanSheet in the root layout), over whatever page is shown. Each view is a step of its own in the browser's
 * history, so "Back" closes it: the plan, on top of it "remind me later" or the form.
 */
export type PlanStep =
	| { view: 'show' | 'later'; vehicle: string; id: string }
	/** `id` null: a new one. `below`: the steps of this sheet that lie under the form. */
	| { view: 'form'; vehicle: string; id: string | null; kind: PlanKind; below: number };

let opener = $state.raw<HTMLElement | null>(null);

/** What opened it gets the focus back. */
export const planOpener = (): HTMLElement | null => (opener?.isConnected ? opener : null);

/** Another plan takes the place of the one that is open beside the page, which may ask first. */
export function openPlan(vehicle: string, id: string, from: HTMLElement | null = null): void {
	leaveThen(() => {
		opener = from;
		void pushState('', { ...page.state, plan: { view: 'show', vehicle, id } });
	});
}

export function newPlan(vehicle: string, kind: PlanKind, from: HTMLElement | null = null): void {
	leaveThen(() => {
		opener = from;
		void pushState('', {
			...page.state,
			plan: { view: 'form', vehicle, id: null, kind, below: 0 }
		});
	});
}
