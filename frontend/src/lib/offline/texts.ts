import { currencyDecimals } from '#lib/currency.ts';
import { formatDecimals } from '#lib/number.ts';
import { isFreeFuel } from '#lib/history/stops.ts';
import { m } from '#lib/paraglide/messages.js';
import { readStopFailure } from '#lib/stops/answers.ts';
import { valuesOfBody } from '#lib/stops/form.ts';
import { waitingStops } from './provisional.ts';
import type { OutboxEntry } from './store.ts';

/** The amount paid of a waiting stop, as calculated here. */
export function amountOf(entry: OutboxEntry): string {
	const [{ stop }] = waitingStops([entry], null);
	if (isFreeFuel(stop)) return m.stop_free();
	return `${formatDecimals(stop.paid_total, currencyDecimals(stop.currency))} ${stop.currency}`;
}

/** Why the server refused the stop, in one text; at a field its error, without what is said about the form around it. */
export function reasonText({ failure, body, vehicle_currency }: OutboxEntry): string {
	if (failure === null) return '';
	const code = failure.kind === 'problem' ? failure.code : '';
	if (code === 'forbidden') return m.waiting_no_access();
	if (code === 'not_found') return m.waiting_vehicle_gone();
	if (code === 'vehicle_archived') return m.waiting_archived();
	if (code === 'stop_exists') return m.waiting_exists();
	if (code === 'stop_deleted') return m.waiting_deleted();
	if (code === 'id_taken') return m.waiting_taken();
	const { errors, message } = readStopFailure(failure, valuesOfBody(body, vehicle_currency));
	return [...new Set(Object.values(errors))].join(' ') || message;
}

/** After saving without an answer: it is on this device, not on the server. */
export const keptText = (entry: OutboxEntry): string =>
	m.waiting_saved({ amount: amountOf(entry) });

/** What a run has done with stops nobody was waiting for; null: nothing to say. */
export function reportText(confirmed: number, refused: number): string | null {
	if (refused > 0) {
		return refused === 1 ? m.sync_refused_one() : m.sync_refused({ count: String(refused) });
	}
	if (confirmed === 0) return null;
	return confirmed === 1 ? m.sync_done_one() : m.sync_done({ count: String(confirmed) });
}

export const countText = (count: number): string =>
	count === 1 ? m.waiting_count_one() : m.waiting_count({ count: String(count) });
