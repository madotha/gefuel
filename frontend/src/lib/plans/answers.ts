import type { Failure } from '#lib/api/client.ts';
import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
import { m } from '#lib/paraglide/messages.js';

/** The server's answers about plans in words. */

/** Codes to texts, each at the field that is on the screen. */
export const planFieldTexts = (errors: Record<string, string>): Record<string, string> =>
	Object.fromEntries(Object.entries(errors).map(([field, code]) => [field, textOf(field, code)]));

function textOf(field: string, code: string): string {
	switch (`${field}:${code}`) {
		case 'category:required':
			return m.cost_choose_kind();
		case 'due_date:required':
			return m.plan_due_required();
		case 'due_date:out_of_range':
			return m.plan_date_out_of_range();
		case 'term_end:out_of_range':
			return m.cost_period_before_start();
		case 'repeat_months:out_of_range':
		case 'renew_months:out_of_range':
			return m.plan_count_range({ least: '1', most: '240' });
		case 'notice_months:out_of_range':
			return m.plan_count_range({ least: '0', most: '60' });
		case 'lead_days:out_of_range':
			return m.plan_count_range({ least: '0', most: '366' });
		case 'repeat_km:out_of_range':
			return m.plan_km_range();
		case 'until:out_of_range':
		case 'until:invalid':
			return m.plan_later_range();
	}
	if (field.endsWith('_km')) {
		if (code === 'out_of_range') return m.field_odometer_out_of_range();
		return fieldMessage('odometer_km', code);
	}
	if (code === 'invalid_number' || code === 'invalid')
		return field.endsWith('_months') || field.endsWith('_days')
			? m.plan_whole_number()
			: fieldMessage(field, code);
	return fieldMessage(field, code);
}

/** What went wrong with something done to a plan, where no field is to blame. */
export function planFailure(failure: Failure): string {
	if (failure.kind === 'network') return m.plan_not_sent();
	if (failure.kind === 'validation') {
		const [first] = failure.errors;
		return first?.field === 'completes'
			? m.plan_gone_text()
			: first
				? textOf(first.field, first.code)
				: failureMessage(failure);
	}
	if (failure.kind !== 'problem') return failureMessage(failure);
	switch (failure.code) {
		case 'forbidden':
			return m.plan_no_access();
		case 'costs_off':
			return m.plan_costs_off();
		case 'too_many_plans':
			return m.plan_too_many();
		case 'too_many_costs':
			return m.cost_too_many();
		case 'plan_changed':
			return m.plan_changed();
		case 'nothing_due':
			return m.plan_nothing_left();
		case 'not_found':
			return m.plan_gone_text();
		case 'plan_deleted':
			return m.plan_deleted_before();
	}
	return failureMessage(failure);
}

/** The plan is not there any more, or done by somebody else: whoever shows it closes it. */
export const isGone = (failure: Failure): boolean =>
	(failure.kind === 'problem' && failure.code === 'not_found') ||
	(failure.kind === 'validation' && failure.errors.some(({ field }) => field === 'completes'));
