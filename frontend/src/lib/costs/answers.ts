import type { Cost, Failure } from '#lib/api/client.ts';
import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
import { formatExact } from '#lib/history/stops.ts';
import { m } from '#lib/paraglide/messages.js';
import { neighboursText, type StopAnswer, type StopProblem } from '#lib/stops/answers.ts';
import { categoryName } from './categories.ts';

/** Codes to texts, each at the field that is on the screen. */
export const costFieldTexts = (errors: Record<string, string>): Record<string, string> =>
	Object.fromEntries(
		Object.entries(errors).map(([name, code]) => {
			const field = name === 'occurred_at' ? 'date' : name;
			return [field, textOf(field, code)];
		})
	);

function textOf(field: string, code: string): string {
	switch (`${field}:${code}`) {
		case 'category:required':
			return m.cost_choose_kind();
		case 'date:required':
			return m.cost_date_required();
		case 'date:out_of_range':
			return m.field_occurred_at_out_of_range();
		case 'warranty_km:not_above_odometer':
			return m.cost_warranty_km_low();
		case 'warranty_until:before_date':
			return m.cost_warranty_before_date();
		case 'period_until:before_start':
			return m.cost_period_before_start();
		case 'note:too_long':
			return m.field_note_too_long();
	}
	if (code === 'out_of_range') {
		if (field.endsWith('_km')) return m.field_odometer_out_of_range();
		if (field !== 'amount') return m.cost_date_too_early();
	}
	return fieldMessage(field === 'warranty_km' ? 'odometer_km' : field, code);
}

/** The server's answer to a refused cost in words; for a new one and for an edit. */
export function readCostFailure(failure: Failure): StopAnswer {
	const answer = (message: string, problem: StopProblem = null): StopAnswer => ({
		errors: {},
		message,
		problem
	});
	if (failure.kind === 'validation') {
		const codes = Object.fromEntries(failure.errors.map((e) => [e.field, e.code]));
		return { ...answer(m.error_check_fields()), errors: costFieldTexts(codes) };
	}
	if (failure.kind === 'network') return answer(m.cost_lost_connection(), 'lost');
	if (failure.kind === 'retry')
		return answer(`${failureMessage(failure)} ${m.stop_kept()}`, 'lost');
	if (failure.kind !== 'problem') return answer(failureMessage(failure));
	switch (failure.code) {
		case 'odometer_out_of_order': {
			const text = neighboursText(failure.neighbours ?? { previous: null, next: null });
			return { ...answer(m.error_check_fields()), errors: { odometer_km: text } };
		}
		case 'cost_exists':
			return answer(m.cost_exists(), 'exists');
		case 'cost_deleted':
			return answer(m.cost_deleted_before(), 'deleted');
		case 'id_taken':
			return answer(m.cost_id_taken(), 'taken');
		case 'costs_off':
			return answer(m.cost_off());
		case 'too_many_costs':
			return answer(m.cost_too_many());
		case 'forbidden':
			return answer(m.cost_no_access(), 'access');
		case 'vehicle_archived':
			return answer(m.cost_vehicle_archived(), 'access');
		case 'not_found':
			return answer(m.stop_vehicle_gone(), 'access');
	}
	// An error page of a proxy says nothing about the cost, like no answer at all.
	if (failure.status >= 500) {
		if (failure.code === '') return answer(m.cost_lost_connection(), 'lost');
		return answer(`${failureMessage(failure)} ${m.stop_kept()}`, 'lost');
	}
	return answer(failureMessage(failure));
}

/** "340.00 CHF", or that no amount was recorded. */
export const amountOf = (cost: Pick<Cost, 'amount' | 'currency'>): string =>
	cost.amount ? `${formatExact(cost.amount)} ${cost.currency}` : m.cost_no_amount();

/** What a cost is called: its title, else its kind. */
export const costTitle = (cost: Pick<Cost, 'title' | 'category'>): string =>
	cost.title ?? categoryName(cost.category);

export const costSavedText = (cost: Cost): string =>
	m.cost_saved({ what: costTitle(cost), amount: amountOf(cost) });
