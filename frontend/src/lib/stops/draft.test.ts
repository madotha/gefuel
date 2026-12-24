import { beforeEach, describe, expect, it, vi } from 'vitest';
import {
	draftOf,
	dropDraft,
	dropDrafts,
	phonePlaceOf,
	readDraft,
	restoreValues,
	writeDraft
} from './draft.ts';
import { checkStop, emptyStop } from './form.ts';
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

	it('reads the amounts of a draft of 0.6.1, whose total was the one before the discount', () => {
		const empty = emptyStop('CHF', now);
		const restored = (more: object) =>
			restoreValues(empty, {
				...draft,
				values: {
					volume_l: '40.3',
					price_entry: 'total',
					pump_total: '74.1',
					paid_total: '',
					...more
				}
			});
		const amounts = (more: object) => {
			const { paid, effective, paid_total } = restored(more);
			return [paid, effective, paid_total];
		};
		const coupon = { coupon: true, coupon_per_l: '0.05' };
		const number = (value: string) =>
			expect.stringMatching(new RegExp(`^${value.replace('.', '[.,]')}$`));
		expect(amounts({})).toEqual([number('74.1'), '', '']);
		expect(amounts(coupon)).toEqual([number('72.09'), '', '']);
		expect(amounts({ ...coupon, paid_total: '72.10' })).toEqual(['72.10', number('72.09'), '']);
		// Without the litres it is not known: empty, never the wrong amount.
		expect(amounts({ ...coupon, volume_l: '' })).toEqual(['', '', '']);
		const unit = { price_entry: 'unit', pump_total: '', paid_total: '70' };
		expect(amounts(unit)).toEqual(['', '', '70']);
		// One that was sent already is the same request again.
		const { body } = checkStop(
			{ ...restored(coupon), odometer_km: '1' },
			{ vehicleCurrency: 'CHF', now }
		);
		expect(body).toMatchObject({ pump_total: '74.1', paid_entry: 'calculated' });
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

	it("keeps the phone's location only once the stop was sent, then exactly", () => {
		const values = typed({ station_name: 'Neu', station_lat: '30.1', station_lon: '40.1' });
		const form = { id: 'a', values, savedAt: draft.savedAt, timeChanged: false, locatedAt: 1000 };
		const unsent = draftOf({ ...form, sentAt: null });
		expect(JSON.stringify(unsent)).not.toMatch(/30\.1|40\.1|locatedAt/);
		expect(unsent.values).toMatchObject({ station_name: 'Neu' });
		expect(phonePlaceOf(unsent)).toBeNull();

		writeDraft('mia', 'kombi', draftOf({ ...form, sentAt: '2026-12-01T08:00:00+01:00' }));
		const sent = readDraft('mia', 'kombi');
		expect(sent && restoreValues(emptyStop('CHF', now), sent)).toEqual(values);
		expect(phonePlaceOf(sent)).toEqual({ lat: '30.1', lon: '40.1', at: 1000 });
	});

	it("keeps a picked station's place at once, and the time only when it was changed", () => {
		const values = typed({ station_lat: '30.1', station_lon: '40.1' });
		const form = { id: 'a', values, sentAt: null, savedAt: draft.savedAt, locatedAt: null };
		const { occurred_at, ...rest } = values;
		expect(draftOf({ ...form, timeChanged: false }).values).toEqual(rest);
		expect(draftOf({ ...form, timeChanged: true }).values).toEqual({ ...rest, occurred_at });
	});
});
