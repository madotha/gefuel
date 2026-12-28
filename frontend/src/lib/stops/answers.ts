import type { Failure, FuelStop, OdometerNeighbours } from '#lib/api/client.ts';
import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { formatDecimals, formatNumber, formatWallTime } from '#lib/number.ts';
import { isFreeFuel } from '#lib/history/stops.ts';
import { m } from '#lib/paraglide/messages.js';
import { visibleField, type StopValues } from './form.ts';
import type { StopWarning } from './warnings.ts';

/** Codes to texts, each at the field that is on the screen. */
export function fieldTexts(
	errors: Record<string, string>,
	values: StopValues
): Record<string, string> {
	return Object.fromEntries(
		Object.entries(errors).map(([field, code]) => [
			visibleField(field, values),
			// The note of an invitation has another limit.
			field === 'note' && code === 'too_long' ? m.field_note_too_long() : fieldMessage(field, code)
		])
	);
}

/** Where the odometer has to lie, with the date and reading of the stops next to it. */
export function neighboursText({ previous, next }: OdometerNeighbours): string {
	const km = (stop: { odometer_km: string }) => formatNumber(stop.odometer_km);
	const date = (stop: { occurred_at: string }) => formatWallTime(stop.occurred_at);
	if (previous && next) {
		return m.stop_odometer_between({
			from: km(previous),
			from_date: date(previous),
			to: km(next),
			to_date: date(next)
		});
	}
	if (previous) return m.stop_odometer_after({ km: km(previous), date: date(previous) });
	if (next) return m.stop_odometer_before({ km: km(next), date: date(next) });
	return m.field_invalid();
}

/** What the page has to offer after a refused or lost save, besides correcting fields. */
export type StopProblem =
	/** The server may or may not have stored the stop: send the same again. */
	| 'lost'
	/** The ID is stored with other values. */
	| 'exists'
	/** The ID cannot be used any more: only a new one can. */
	| 'deleted'
	| 'taken'
	/** The vehicle is gone or archived, or the user may no longer write to it. */
	| 'access'
	| null;

export interface StopAnswer {
	/** Field to text. */
	errors: Record<string, string>;
	message: string;
	problem: StopProblem;
}

/** The server's answer to a refused stop in words; for a new stop and for an edit. */
export function readStopFailure(failure: Failure, values: StopValues): StopAnswer {
	const answer = (message: string, problem: StopProblem = null): StopAnswer => ({
		errors: {},
		message,
		problem
	});
	if (failure.kind === 'validation') {
		const codes = Object.fromEntries(failure.errors.map((e) => [e.field, e.code]));
		return { ...answer(m.error_check_fields()), errors: fieldTexts(codes, values) };
	}
	if (failure.kind === 'network') return answer(m.stop_lost_connection(), 'lost');
	if (failure.kind === 'retry') {
		return answer(`${failureMessage(failure)} ${m.stop_kept()}`, 'lost');
	}
	if (failure.kind !== 'problem') return answer(failureMessage(failure));
	switch (failure.code) {
		case 'odometer_out_of_order': {
			const text = neighboursText(failure.neighbours ?? { previous: null, next: null });
			return { ...answer(m.error_check_fields()), errors: { odometer_km: text } };
		}
		case 'stop_exists':
			return answer(m.stop_exists(), 'exists');
		case 'stop_deleted':
			return answer(m.stop_deleted(), 'deleted');
		case 'id_taken':
			return answer(m.stop_id_taken(), 'taken');
		case 'forbidden':
			return answer(m.stop_no_access(), 'access');
		case 'vehicle_archived':
			return answer(m.stop_vehicle_archived(), 'access');
		case 'not_found':
			return answer(m.stop_vehicle_gone(), 'access');
	}
	// An error page of a proxy says nothing about the stop, like no answer at all.
	if (failure.status >= 500) {
		const text = failure.code === '' ? m.stop_lost_connection() : failureMessage(failure);
		return answer(failure.code === '' ? text : `${text} ${m.stop_kept()}`, 'lost');
	}
	return answer(failureMessage(failure));
}

export function warningText(warning: StopWarning): string {
	switch (warning.kind) {
		case 'tank':
			return m.stop_warn_tank({
				litres: formatNumber(warning.litres),
				tank: formatNumber(warning.tank)
			});
		case 'price':
			return m.stop_warn_price({
				price: formatDecimals(warning.price, 3),
				last: formatDecimals(warning.last, 3),
				currency: warning.currency
			});
		case 'jump':
			return m.stop_warn_jump({ km: formatNumber(warning.km) });
		case 'same':
			return m.stop_warn_same();
		case 'consumption':
			return m.stop_warn_consumption({ value: formatDecimals(warning.value, 1) });
		case 'paid': {
			const decimals = currencyDecimals(warning.currency);
			return m.stop_warn_paid({
				paid: formatDecimals(warning.paid, decimals),
				effective: formatDecimals(warning.effective, decimals),
				currency: warning.currency
			});
		}
	}
}

/** The short message after saving: the amount as the server stored it, and the consumption or why there is none. */
export function savedText(stop: FuelStop): string {
	const amount = isFreeFuel(stop)
		? m.stop_free()
		: `${formatDecimals(stop.paid_total, currencyDecimals(stop.currency))} ${stop.currency}`;
	return `${m.stop_saved({ amount })} ${consumptionText(stop)}`;
}

function consumptionText(stop: FuelStop): string {
	const { state, l_per_100km } = stop.consumption;
	if (state === 'known' && l_per_100km) {
		return m.stop_saved_consumption({ value: formatDecimals(l_per_100km, 1) });
	}
	if (state === 'void') return m.stop_saved_void();
	if (!stop.is_full) return m.stop_saved_partial();
	if (stop.odometer_km == null) return m.stop_saved_no_odometer();
	return m.stop_saved_first();
}
