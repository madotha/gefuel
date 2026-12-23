import type { CreateFuelStop, FuelStop } from '#lib/api/client.ts';
import { uuidv7 } from '#lib/uuid.ts';
import { waitingStops } from './provisional.ts';
import { OfflineStore, type NewEntry, type OutboxEntry } from './store.ts';

/** Helpers for the tests of the outbox. */

export const freshStore = () => new OfflineStore(`test-${uuidv7()}`);

export function newEntry(
	more: Partial<Omit<NewEntry, 'body'>> & { body?: Partial<CreateFuelStop> } = {}
): NewEntry {
	const id = more.id ?? uuidv7();
	return {
		id,
		user: 'mia',
		vehicle: 'kombi',
		vehicle_name: 'Kombi',
		vehicle_currency: 'CHF',
		saved_at: '2026-03-08T13:31:00Z',
		...more,
		body: {
			occurred_at: '2026-03-08T14:30:00+01:00',
			odometer_km: '48215',
			is_full: true,
			missed_previous: false,
			volume_l: '40.2',
			price_entry: 'total',
			pump_total: '74.1',
			pump_price_per_l: null,
			paid_entry: 'calculated',
			currency: 'CHF',
			...more.body,
			id
		}
	};
}

/** What the server answers for a request. */
export const stopFor = (body: CreateFuelStop): FuelStop =>
	waitingStops(
		[{ ...newEntry({ id: body.id ?? '', body }), state: 'waiting' } as OutboxEntry],
		null
	)[0].stop;
