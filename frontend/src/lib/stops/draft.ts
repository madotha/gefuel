import { fromOlderForm, type StopValues } from './form.ts';
import type { PhonePlace } from './nearby.ts';

/**
 * The unsent form for a new stop, on this device only: one per user and vehicle, so nobody reads another account's. It
 * holds the stop's ID too, which makes sending it again safe. Without storage (private window, full disk) the form works
 * as before, only without the draft.
 */
export interface StopDraft {
	id: string;
	/**
	 * Without `occurred_at` unless the time was changed or sent: a new stop is now. Without the phone's location (from
	 * "Nearby") until it was sent: before that, it is not kept anywhere.
	 */
	values: Partial<StopValues>;
	/** The instant as sent; set once sending was tried and the answer is not known. */
	sentAt: string | null;
	/** The coordinates are the phone's, taken at this moment (ms since 1970); left out when they are not. */
	locatedAt?: number;
	/** When it was last changed (ISO). */
	savedAt: string;
}

/** The draft of a form: what of it may be stored on the device. */
export function draftOf(form: {
	id: string;
	values: StopValues;
	sentAt: string | null;
	savedAt: string;
	/** The time is not the one the form started with. */
	timeChanged: boolean;
	/** When the phone's location was taken, if the coordinates are the phone's. */
	locatedAt: number | null;
}): StopDraft {
	const { id, sentAt, savedAt, locatedAt } = form;
	const values: Partial<StopValues> = { ...form.values };
	if (sentAt === null && !form.timeChanged) delete values.occurred_at;
	// Once sent the server may have the place, and a retry after a reload has to say exactly the same.
	if (sentAt === null && locatedAt !== null) {
		delete values.station_lat;
		delete values.station_lon;
	}
	return {
		id,
		values,
		sentAt,
		savedAt,
		...(sentAt !== null && locatedAt !== null ? { locatedAt } : {})
	};
}

/** The phone's location in a draft that was sent. */
export function phonePlaceOf(draft: StopDraft | null): Omit<PhonePlace, 'accuracy'> | null {
	const { station_lat: lat, station_lon: lon } = draft?.values ?? {};
	return draft?.locatedAt !== undefined && lat && lon ? { lat, lon, at: draft.locatedAt } : null;
}

const PREFIX = 'gefuel.stop-draft.';
const keyOf = (user: string, vehicle: string) => `${PREFIX}${user}.${vehicle}`;

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem' | 'key' | 'length'>;

function store(): Store | null {
	try {
		return localStorage;
	} catch {
		return null;
	}
}

const isObject = (value: unknown): value is Record<string, unknown> =>
	typeof value === 'object' && value !== null && !Array.isArray(value);

export function readDraft(user: string, vehicle: string): StopDraft | null {
	try {
		const draft: unknown = JSON.parse(store()?.getItem(keyOf(user, vehicle)) ?? 'null');
		if (!isObject(draft) || !isObject(draft.values)) return null;
		if (typeof draft.id !== 'string' || typeof draft.savedAt !== 'string') return null;
		return {
			id: draft.id,
			values: draft.values,
			sentAt: typeof draft.sentAt === 'string' ? draft.sentAt : null,
			savedAt: draft.savedAt,
			...(typeof draft.locatedAt === 'number' ? { locatedAt: draft.locatedAt } : {})
		};
	} catch {
		return null;
	}
}

/** False when the device does not store it: then only the open form holds everything. */
export function writeDraft(user: string, vehicle: string, draft: StopDraft): boolean {
	try {
		const to = store();
		to?.setItem(keyOf(user, vehicle), JSON.stringify(draft));
		return to !== null;
	} catch {
		return false;
	}
}

export function dropDraft(user: string, vehicle: string): void {
	try {
		store()?.removeItem(keyOf(user, vehicle));
	} catch {
		// Nothing was stored then.
	}
}

/** Signing out: no draft stays. With `except` (the user who signed in) only the drafts of other accounts go. */
export function dropDrafts(except?: string): void {
	const from = store();
	if (from === null) return;
	const keys = Array.from({ length: from.length }, (_, i) => from.key(i) ?? '');
	for (const key of keys) {
		if (!key.startsWith(PREFIX)) continue;
		if (except === undefined || !key.startsWith(keyOf(except, ''))) from.removeItem(key);
	}
}

/** The draft over the empty form; a value of another kind (an older version of the app) is left out. */
export function restoreValues(empty: StopValues, draft: StopDraft): StopValues {
	const known = Object.entries(draft.values).filter(
		([field, value]) => field in empty && typeof value === typeof empty[field as keyof StopValues]
	);
	const values: StopValues = { ...empty, ...Object.fromEntries(known) };
	// Up to 0.6.1 the form asked for the total before the discount, and had no other.
	const older = 'pump_total' in draft.values && !('paid' in draft.values);
	return older ? fromOlderForm(values) : values;
}
