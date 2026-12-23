import { refreshAll } from '$app/navigation';
import { api, failureOf, type FuelStop, type NextStop } from '#lib/api/client.ts';
import { failureMessage } from '#lib/api/messages.ts';
import { formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { neighboursText } from '#lib/stops/answers.ts';
import { toast } from '#lib/toast.svelte.ts';
import { stopHistory } from './history.svelte.ts';

export const UNDO_MS = 10_000;

/** What every page shows about stops is loaded again: the history here, the rest through their load functions. */
export async function reloadStops(): Promise<void> {
	await Promise.all([stopHistory.refresh(), refreshAll()]);
}

/**
 * Deletes the stop, takes it out of the history and offers to undo it. Throws when the server refuses, also when it
 * asks first (consumption_gap).
 */
export async function removeStop(
	vehicle: string,
	stop: FuelStop,
	onGap: 'ask' | 'just_delete' | NextStop
): Promise<void> {
	await api.deleteFuelStop(vehicle, stop.id, onGap);
	offerUndo(vehicle, stop);
}

export function offerUndo(vehicle: string, stop: FuelStop): void {
	stopHistory.drop(stop.id);
	toast.show({
		text: m.detail_deleted({ date: formatDate(stop.local_date) }),
		action: { label: m.action_undo(), run: () => undo(vehicle, stop) },
		ms: UNDO_MS
	});
}

async function undo(vehicle: string, stop: FuelStop): Promise<void> {
	try {
		await api.restoreFuelStop(vehicle, stop.id);
		toast.show({ text: m.detail_restored() });
	} catch (caught) {
		const failure = failureOf(caught);
		const code = failure.kind === 'problem' ? failure.code : '';
		if (failure.kind === 'problem' && code === 'odometer_out_of_order') {
			toast.show({
				text: m.detail_undo_refused({
					km: formatNumber(stop.odometer_km ?? '0'),
					reason: neighboursText(failure.neighbours ?? { previous: null, next: null })
				}),
				ms: 20_000
			});
		} else if (code === 'not_found') {
			toast.show({ text: m.detail_undo_gone(), ms: UNDO_MS });
		} else {
			toast.show({
				text: m.detail_undo_failed({ reason: failureMessage(failure) }),
				action: { label: m.action_retry(), run: () => undo(vehicle, stop) },
				ms: UNDO_MS
			});
			return;
		}
	}
	await reloadStops();
}
