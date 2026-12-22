import type { StopValues } from './form.ts';

/**
 * The unsent form for a new stop, on this device only: one per user and vehicle, so nobody reads another account's. It
 * holds the stop's ID too, which makes sending it again safe. Without storage (private window, full disk) the form works
 * as before, only without the draft.
 */
export interface StopDraft {
	id: string;
	/** Without `occurred_at` unless the time was changed or sent: a new stop is now. */
	values: Partial<StopValues>;
	/** The instant as sent; set once sending was tried and the answer is not known. */
	sentAt: string | null;
	/** When it was last changed (ISO). */
	savedAt: string;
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
			savedAt: draft.savedAt
		};
	} catch {
		return null;
	}
}

export function writeDraft(user: string, vehicle: string, draft: StopDraft): void {
	try {
		store()?.setItem(keyOf(user, vehicle), JSON.stringify(draft));
	} catch {
		// Full or not allowed: the form itself still holds everything.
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
	return { ...empty, ...Object.fromEntries(known) };
}
