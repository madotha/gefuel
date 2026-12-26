import { api, type Me } from '#lib/api/client.ts';

/**
 * The person's day and the hours of reminders follow the time zone of the device they use: it is told to the account when none is stored yet or
 * another one is. There is no question and no choice. With devices in two zones the one used last counts. What cannot be stored (no
 * connection, a name the server does not know) is tried again when the app starts the next time.
 */

/** The browser's zone; null: it does not say. */
export function deviceZone(): string | null {
	try {
		return Intl.DateTimeFormat().resolvedOptions().timeZone || null;
	} catch {
		return null;
	}
}

/** What the account has to be told; null: nothing. */
export const zoneToTell = (stored: string | null | undefined, device: string | null) =>
	device !== null && device !== stored ? device : null;

/** Told in this session, whether it was stored or not: by account and zone. */
let told = '';

export function tellTimeZone(me: Pick<Me, 'id' | 'time_zone'>): void {
	const zone = zoneToTell(me.time_zone, deviceZone());
	const key = `${me.id} ${zone}`;
	if (zone === null || told === key) return;
	told = key;
	void api.setTimeZone(zone).catch(() => undefined);
}
