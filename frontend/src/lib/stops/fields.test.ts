import { describe, expect, it } from 'vitest';
import type { Me } from '#lib/api/client.ts';
import {
	fieldKeys,
	fieldsWith,
	filledFields,
	moreHint,
	placesFor,
	placesOf,
	shownPlaces,
	standardPlaces
} from './fields.ts';
import { emptyStop, valuesOfStop } from './form.ts';
import { stop, typed } from './samples.ts';

const chosen = (fuel_stop: Record<string, string>) =>
	placesOf({ form_fields: { fuel_stop } } as Pick<Me, 'form_fields'>);

describe('the places of the fields', () => {
	it('are those of today for whoever chose nothing', () => {
		const at = (place: string) => fieldKeys.filter((key) => standardPlaces()[key] === place);
		expect(at('form')).toEqual(['station', 'coupon', 'date']);
		expect(at('hidden')).toEqual(['effective', 'trip_a', 'trip_b']);
		expect(chosen({})).toEqual(standardPlaces());
		// Stored on this device by an app that did not know the setting; signed out.
		expect(placesOf({} as Me)).toEqual(standardPlaces());
		expect(placesOf(null)).toEqual(standardPlaces());
	});

	it('take over what the account says, and nothing this app does not know', () => {
		expect(chosen({ trip_a: 'form', note: 'hidden' })).toEqual({
			...standardPlaces(),
			trip_a: 'form',
			note: 'hidden'
		});
		expect(chosen({ trip_c: 'form', tags: 'footer', date: 'hidden' })).toEqual(standardPlaces());
		expect(fieldKeys.filter((key) => !placesFor(key).includes('hidden'))).toEqual([
			'date',
			'currency',
			'odometer_unknown',
			'missed_previous'
		]);
	});

	it('bring up a hidden field with a value or an error, below "more details"', () => {
		const places = chosen({ station: 'hidden', coupon: 'hidden', note: 'hidden' });
		const stored = valuesOfStop(stop({ note: 'n', trip_a_km: '0', paid_entry: 'typed' }));
		const shown = shownPlaces(places, filledFields(stored, 'CHF'));
		expect(shown).toEqual({ ...places, effective: 'more', note: 'more', trip_a: 'more' });
		expect(shownPlaces(places, fieldsWith({ coupon_per_l: 'x' })).coupon).toBe('more');
		expect(shownPlaces(places, fieldsWith({ volume_l: 'x' }))).toEqual(places);
	});

	it('show the effective price only where something was paid that differs', () => {
		const needed = (values: Parameters<typeof typed>[0]) => filledFields(typed(values), 'CHF');
		expect(needed({ paid: '27.05', effective: '27.03' })).toContain('effective');
		expect(needed({ paid: '27.05' })).not.toContain('effective');
		// Typed the other way: it does not count, so it does not show.
		expect(needed({ price_entry: 'unit', effective: '27.03' })).not.toContain('effective');
	});

	it('know which fields have something in them', () => {
		const filled = (values: Parameters<typeof typed>[0]) =>
			filledFields({ ...emptyStop('CHF', new Date()), ...values }, 'CHF');
		expect(filled({ volume_l: '40', odometer_km: '1' })).toEqual([]);
		expect(filled({ coupon: true, currency: 'EUR', odometer_unknown: true })).toEqual([
			'coupon',
			'currency',
			'odometer_unknown'
		]);
		expect(filled({ occurred_at: '2026-01-01T08:00', fuel_type: 'diesel' })).toEqual([
			'date',
			'fuel'
		]);
	});

	it('name what is folded away', () => {
		const standard = moreHint(standardPlaces());
		expect(moreHint(chosen({ trip_a: 'form' }))).toBe(standard);
		expect(moreHint(chosen({ currency: 'form' }))).not.toBe(standard);
		expect(moreHint(chosen({ currency: 'form' }))).not.toContain('Währung');
	});
});
