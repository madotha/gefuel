import { refreshAll } from '$app/navigation';
import { api, failureOf, type NextStop } from '#lib/api/client.ts';
import { failureMessage } from '#lib/api/messages.ts';
import { formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { neighboursText } from '#lib/stops/answers.ts';
import { toast } from '#lib/toast.svelte.ts';
import { inbox } from '#lib/inbox/inbox.svelte.ts';
import { isCost, type Entry } from './entry.ts';
import { stopHistory } from './history.svelte.ts';

export const UNDO_MS = 10_000;

/** What every page shows about stops and costs is loaded again: the history here, the rest through their load functions. */
export async function reloadEntries(): Promise<void> {
	await Promise.all([stopHistory.refresh(), refreshAll()]);
}

/**
 * Deletes the stop or cost, takes it out of the history and offers to undo it. Throws when the server refuses, for a stop also when
 * it asks first (consumption_gap).
 */
export async function removeEntry(
	vehicle: string,
	entry: Entry,
	onGap: 'ask' | 'just_delete' | NextStop
): Promise<void> {
	await (isCost(entry)
		? api.deleteCost(vehicle, entry.id)
		: api.deleteFuelStop(vehicle, entry.id, onGap));
	offerUndo(vehicle, entry);
	planMoved(entry);
}

/** The plan that a cost completed is open again, or done again: what the inbox says of it changes. */
function planMoved(entry: Entry): void {
	if (isCost(entry) && entry.plan) inbox.changed();
}

export function offerUndo(vehicle: string, entry: Entry): void {
	stopHistory.drop(entry.id);
	const date = formatDate(entry.local_date);
	toast.show({
		text: isCost(entry) ? m.cost_deleted({ date }) : m.detail_deleted({ date }),
		action: { label: m.action_undo(), run: () => undo(vehicle, entry) },
		ms: UNDO_MS
	});
}

async function undo(vehicle: string, entry: Entry): Promise<void> {
	const cost = isCost(entry);
	try {
		await (cost ? api.restoreCost(vehicle, entry.id) : api.restoreFuelStop(vehicle, entry.id));
		toast.show({ text: cost ? m.cost_restored() : m.detail_restored() });
		planMoved(entry);
	} catch (caught) {
		const failure = failureOf(caught);
		const code = failure.kind === 'problem' ? failure.code : '';
		if (failure.kind === 'problem' && code === 'odometer_out_of_order') {
			toast.show({
				text: m.detail_undo_refused({
					km: formatNumber(entry.odometer_km ?? '0'),
					reason: neighboursText(failure.neighbours ?? { previous: null, next: null })
				}),
				ms: 20_000
			});
		} else if (code === 'not_found') {
			toast.show({ text: cost ? m.cost_undo_gone() : m.detail_undo_gone(), ms: UNDO_MS });
		} else {
			const reason = failureMessage(failure);
			toast.show({
				text: cost ? m.cost_undo_failed({ reason }) : m.detail_undo_failed({ reason }),
				action: { label: m.action_retry(), run: () => undo(vehicle, entry) },
				ms: UNDO_MS
			});
			return;
		}
	}
	await reloadEntries();
}
