import { beforeEach, describe, expect, it, vi } from 'vitest';
import { dropDraft, dropDrafts, readDraft, restoreValues, writeDraft } from './draft.ts';
import { emptyStop } from './form.ts';
import { now, typed } from './samples.ts';

const entries = new Map<string, string>();
const storage = {
	get length() {
		return entries.size;
	},
	key: (index: number) => [...entries.keys()][index] ?? null,
	getItem: (key: string) => entries.get(key) ?? null,
	setItem: (key: string, value: string) => void entries.set(key, value),
	removeItem: (key: string) => void entries.delete(key)
};

const draft = {
	id: 'a',
	values: { volume_l: '42' },
	sentAt: null,
	savedAt: '2026-12-22T17:42:00+01:00'
};

beforeEach(() => {
	entries.clear();
	vi.stubGlobal('localStorage', storage);
});

describe('drafts', () => {
	it('belong to one user and one vehicle', () => {
		writeDraft('mia', 'kombi', draft);
		expect(readDraft('mia', 'kombi')).toEqual(draft);
		expect(readDraft('mia', 'moped')).toBeNull();
		expect(readDraft('tom', 'kombi')).toBeNull();
		dropDraft('mia', 'kombi');
		expect(entries.size).toBe(0);
	});

	it("signing out clears all, signing in another account's", () => {
		entries.set('PARAGLIDE_LOCALE', 'de');
		writeDraft('mia', 'kombi', draft);
		writeDraft('mia', 'moped', draft);
		writeDraft('tom', 'kombi', draft);
		dropDrafts('mia');
		expect(readDraft('tom', 'kombi')).toBeNull();
		expect(readDraft('mia', 'moped')).toEqual(draft);
		dropDrafts();
		expect([...entries.keys()]).toEqual(['PARAGLIDE_LOCALE']);
	});

	it('a broken or missing store is no draft, never an error', () => {
		entries.set('gefuel.stop-draft.mia.kombi', '{"id":1');
		expect(readDraft('mia', 'kombi')).toBeNull();
		entries.set('gefuel.stop-draft.mia.kombi', '{"id":1,"values":{}}');
		expect(readDraft('mia', 'kombi')).toBeNull();
		vi.stubGlobal('localStorage', {
			...storage,
			setItem: () => {
				throw new Error('full');
			}
		});
		expect(() => writeDraft('mia', 'kombi', draft)).not.toThrow();
	});

	it('restores a draft of an older version of the app, which knew no coordinates, without any', () => {
		const empty = emptyStop('CHF', now);
		const old = { volume_l: '42', station_name: 'Alpha Fuel' };
		expect(restoreValues(empty, { ...draft, values: old })).toEqual({
			...empty,
			...old,
			station_lat: '',
			station_lon: ''
		});
	});

	it('keeps the picked station and its place through the device', () => {
		const empty = emptyStop('CHF', now);
		const values = typed({
			station_name: 'Alpha Fuel',
			station_lat: '47.002',
			station_lon: '8.0005',
			occurred_at: '2026-12-01T08:00'
		});
		writeDraft('mia', 'kombi', { ...draft, sentAt: '2026-12-01T08:00:00+01:00', values });
		const read = readDraft('mia', 'kombi');
		expect(read && restoreValues(empty, read)).toEqual(values);
	});

	it('restores only known fields of the right kind; the time is now unless it was kept', () => {
		const empty = emptyStop('CHF', now);
		const values = { volume_l: '42', is_full: 'no', old: 'x' } as never;
		expect(restoreValues(empty, { ...draft, values })).toEqual({ ...empty, volume_l: '42' });
		const kept = typed({ occurred_at: '2026-12-01T08:00' });
		expect(restoreValues(empty, { ...draft, values: kept })).toEqual(kept);
	});
});
