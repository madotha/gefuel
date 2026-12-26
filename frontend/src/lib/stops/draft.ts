import type { CostValues } from '#lib/costs/form.ts';
import { fromOlderForm, type StopValues } from './form.ts';
import type { PhonePlace } from './nearby.ts';

/**
 * The unsent form for a new stop, on this device only: one per user and vehicle, so nobody reads another account's. It
 * holds the stop's ID too, which makes sending it again safe. Without storage (private window, full disk) the form works
 * as before, only without the draft.
 */
interface Draft<Values> {
	id: string;
	/**
	 * Without `occurred_at` unless the time was changed or sent: a new stop is now. Without the phone's location (from
	 * "Nearby") until it was sent: before that, it is not kept anywhere.
	 */
	values: Partial<Values>;
	/** The instant as sent; set once sending was tried and the answer is not known. */
	sentAt: string | null;
	/** The coordinates are the phone's, taken at this moment (ms since 1970); left out when they are not. */
	locatedAt?: number;
	/** When it was last changed (ISO). */
	savedAt: string;
}
export type StopDraft = Draft<StopValues>;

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

/** Every form has its own; signing out removes all of them. */
const PREFIX = 'gefuel.stop-draft.';
const COST_PREFIX = 'gefuel.cost-draft.';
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

function read<Values>(key: string): Draft<Values> | null {
	try {
		const draft: unknown = JSON.parse(store()?.getItem(key) ?? 'null');
		if (!isObject(draft) || !isObject(draft.values)) return null;
		if (typeof draft.id !== 'string' || typeof draft.savedAt !== 'string') return null;
		return {
			id: draft.id,
			values: draft.values as Partial<Values>,
			sentAt: typeof draft.sentAt === 'string' ? draft.sentAt : null,
			savedAt: draft.savedAt,
			...(typeof draft.locatedAt === 'number' ? { locatedAt: draft.locatedAt } : {})
		};
	} catch {
		return null;
	}
}

/** False when the device does not store it: then only the open form holds everything. */
function write(key: string, draft: Draft<unknown>): boolean {
	try {
		const to = store();
		to?.setItem(key, JSON.stringify(draft));
		return to !== null;
	} catch {
		return false;
	}
}

function drop(key: string): void {
	try {
		store()?.removeItem(key);
	} catch {
		// Nothing was stored then.
	}
}

export const readDraft = (user: string, vehicle: string): StopDraft | null =>
	read<StopValues>(keyOf(user, vehicle));
export const writeDraft = (user: string, vehicle: string, draft: StopDraft): boolean =>
	write(keyOf(user, vehicle), draft);
export const dropDraft = (user: string, vehicle: string): void => drop(keyOf(user, vehicle));

/** The same for the form of a cost. */
const costKey = (user: string, vehicle: string) => `${COST_PREFIX}${user}.${vehicle}`;
export type CostDraft = Draft<CostValues>;
export const costDraft = {
	read: (user: string, vehicle: string): CostDraft | null =>
		read<CostValues>(costKey(user, vehicle)),
	write: (user: string, vehicle: string, draft: CostDraft): boolean =>
		write(costKey(user, vehicle), draft),
	drop: (user: string, vehicle: string): void => drop(costKey(user, vehicle)),
	restore: (empty: CostValues, draft: CostDraft): CostValues => over(empty, draft)
};

/** Signing out: no draft stays. With `except` (the user who signed in) only the drafts of other accounts go. */
export function dropDrafts(except?: string): void {
	const from = store();
	if (from === null) return;
	const keys = Array.from({ length: from.length }, (_, i) => from.key(i) ?? '');
	for (const key of keys) {
		const prefix = [PREFIX, COST_PREFIX].find((each) => key.startsWith(each));
		if (prefix === undefined) continue;
		if (except === undefined || !key.startsWith(`${prefix}${except}.`)) from.removeItem(key);
	}
}

const over = <Values extends object>(empty: Values, draft: Draft<Values>): Values => {
	const known = Object.entries(draft.values).filter(
		([field, value]) => field in empty && typeof value === typeof empty[field as keyof Values]
	);
	return { ...empty, ...Object.fromEntries(known) };
};

/** The draft over the empty form; a value of another kind (an older version of the app) is left out. */
export function restoreValues(empty: StopValues, draft: StopDraft): StopValues {
	const values = over(empty, draft);
	// Up to 0.6.1 the form asked for the total before the discount, and had no other.
	const older = 'pump_total' in draft.values && !('paid' in draft.values);
	return older ? fromOlderForm(values) : values;
}
