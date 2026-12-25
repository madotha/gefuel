import { describe, expect, it } from 'vitest';
import type { FuelStop } from '#lib/api/client.ts';
import { checkStop } from '#lib/stops/form.ts';
import { now, stop } from '#lib/stops/samples.ts';
import {
	editBody,
	editFields,
	editLabel,
	editOf,
	isEdited,
	markBody,
	mergeEdit,
	shownField,
	type EditField,
	type EditValues
} from './edit.ts';
import { positionOf } from './position.ts';

const everything: Partial<FuelStop> = {
	currency: 'EUR',
	fx_rate: '0.94',
	fx_source: 'manual',
	coupon_per_l: '0.05',
	paid_entry: 'typed',
	missed_previous: true,
	is_full: false,
	fuel_type: 'other',
	fuel_type_other: 'E85',
	station_name: 'Teststation',
	station_lat: '1.5',
	station_lon: '-2.25',
	station_osm_id: 'node/1',
	tags: ['a, b', 'c'],
	note: 'n',
	trip_a_km: '500.5',
	version: 7
};

function bodyOf(stored: FuelStop, change: (values: EditValues) => void = () => undefined) {
	const values = editOf(stored);
	change(values);
	const checked = checkStop(values, {
		vehicleCurrency: 'CHF',
		now,
		exactAt: stored.occurred_at
	});
	if (checked.body === null) throw new Error(JSON.stringify(checked.errors));
	return editBody(checked.body, values, stored);
}

describe('the body of an edit', () => {
	it('marks "a stop before is missing" and changes nothing else', () => {
		const stored = stop({ ...everything, missed_previous: false });
		expect(markBody(stored, 'CHF', true)).toEqual({ ...bodyOf(stored), missed_previous: true });
		expect(markBody(stored, 'CHF', false)).toEqual(bodyOf(stored));
	});
	it('keeps every stored value that nobody touched', () => {
		const stored = stop(everything);
		expect(bodyOf(stored, (form) => (form.note = 'changed'))).toEqual({
			version: 7,
			occurred_at: '2026-12-12T08:10:25+01:00',
			odometer_km: '48215',
			is_full: false,
			missed_previous: true,
			volume_l: '40.3',
			price_entry: 'total',
			// The same number as the stored 74.10.
			pump_total: '74.1',
			pump_price_per_l: null,
			coupon_per_l: '0.05',
			paid_entry: 'typed',
			paid_total: '74.1',
			currency: 'EUR',
			fuel_type: 'other',
			fuel_type_other: 'E85',
			station_name: 'Teststation',
			station_lat: '1.5',
			station_lon: '-2.25',
			station_osm_id: 'node/1',
			tags: ['a, b', 'c'],
			note: 'changed',
			trip_a_km: '500.5',
			// Said, not left out: the server would keep what somebody else entered meanwhile.
			trip_b_km: null
		});
	});

	it('sends the rate only when it or the currency changed', () => {
		for (const fx_source of ['manual', 'ecb'] as const) {
			const stored = stop({ ...everything, fx_source });
			expect(bodyOf(stored)).not.toHaveProperty('fx_rate');
			expect(bodyOf(stored, (form) => (form.fx_rate = '0,95')).fx_rate).toBe('0.95');
			const other = bodyOf(stored, (form) => {
				form.currency = 'usd';
				form.fx_rate = '0.94';
			});
			expect([other.currency, other.fx_rate]).toEqual(['USD', '0.94']);
		}
		expect(bodyOf(stop(everything), (form) => (form.fx_rate = '0,940'))).not.toHaveProperty(
			'fx_rate'
		);
	});

	it('asks for the automatic rate when a typed one is emptied or the button was used', () => {
		const typed = stop(everything);
		const ecb = stop({ ...everything, fx_source: 'ecb', fx_rate_date: '2026-12-11' });
		expect(bodyOf(typed)).not.toHaveProperty('refresh_fx_rate');
		expect(bodyOf(ecb)).not.toHaveProperty('refresh_fx_rate');
		const emptied = bodyOf(typed, (form) => (form.fx_rate = ' '));
		expect(emptied.refresh_fx_rate).toBe(true);
		expect(emptied).not.toHaveProperty('fx_rate');
		expect(bodyOf(ecb, (form) => (form.fx_refresh = true)).refresh_fx_rate).toBe(true);
		// A rate typed after that counts, and another currency gets its own rate anyway.
		const both = bodyOf(ecb, (form) => {
			form.fx_refresh = true;
			form.fx_rate = '0.9';
		});
		expect(both.fx_rate).toBe('0.9');
		expect(both).not.toHaveProperty('refresh_fx_rate');
		expect(bodyOf(typed, (form) => (form.currency = 'CHF'))).not.toHaveProperty('refresh_fx_rate');
	});

	it('takes new coordinates, their removal and typed tags', () => {
		const stored = stop(everything);
		const moved = bodyOf(stored, (values) => {
			values.station_lat = '3';
			values.station_lon = '4';
		});
		expect([moved.station_lat, moved.station_lon]).toEqual(['3', '4']);
		const removed = bodyOf(stored, (values) => {
			values.station_lat = '';
			values.station_lon = '';
		});
		expect([removed.station_lat, removed.station_lon]).toEqual([null, null]);
		// Another name is the user's own for the same station; at another place it is another one, and that is said.
		const renamed = bodyOf(stored, (values) => (values.station_name = 'Mine'));
		expect(renamed.station_osm_id).toBe('node/1');
		expect(bodyOf(stored, (values) => (values.station_osm_id = '')).station_osm_id).toBeNull();
		expect(bodyOf(stored, (values) => (values.station_name = '')).station_osm_id).toBeNull();
		// Never half a position.
		const half = bodyOf(stored, (values) => (values.station_lon = ''));
		expect([half.station_lat, half.station_lon]).toEqual([null, null]);
		expect(bodyOf(stored, (form) => (form.tags = 'c, d')).tags).toEqual(['c', 'd']);
	});
});

describe('unsaved changes', () => {
	it('counts the coordinates too', () => {
		const start = editOf(stop(everything));
		expect(isEdited(editOf(stop(everything)), start)).toBe(false);
		expect(isEdited({ ...start, station_lat: '', station_lon: '' }, start)).toBe(true);
		expect(isEdited({ ...start, note: 'x' }, start)).toBe(true);
	});
});

describe('after a version conflict', () => {
	const base = editOf(stop());
	const typed = (form: Partial<EditValues>): EditValues => ({ ...base, ...form });

	it('keeps what was typed, takes the rest and names both', () => {
		const current = editOf(
			stop({
				volume_l: '41',
				station_name: 'Nord',
				station_lat: '1',
				station_lon: '2',
				odometer_km: null,
				price_entry: 'unit',
				pump_price_per_l: '1.9'
			})
		);
		const merged = mergeEdit(base, typed({ volume_l: '42', note: 'mine' }), current);
		expect(merged.kept).toEqual(['volume_l']);
		expect(merged.taken).toEqual(['price', 'odometer', 'station_name', 'position']);
		expect(merged.values).toEqual({ ...current, volume_l: '42', note: 'mine' });
		expect([merged.values.station_lat, merged.values.station_lon]).toEqual(['1', '2']);
		expect(merged.same).toBe(false);
	});

	it('treats fields that belong together as one', () => {
		const merged = mergeEdit(
			base,
			typed({ fuel_type: 'other', fuel_type_other: 'HVO100' }),
			editOf(stop({ fuel_type: 'other', fuel_type_other: 'E10' }))
		);
		expect(merged.kept).toEqual(['fuel_type']);
		expect(merged.values.fuel_type_other).toBe('HVO100');
	});

	it('recognises an edit that arrived without its answer', () => {
		const merged = mergeEdit(base, typed({ volume_l: '42,0' }), editOf(stop({ volume_l: '42' })));
		expect(merged).toMatchObject({ kept: [], taken: [], same: true });
	});

	it('has a name and a value for every field', () => {
		for (const field of Object.keys(editFields) as EditField[]) {
			expect(editLabel[field]()).not.toBe('');
			const all = stop({ ...everything, trip_b_km: '1200' });
			expect(shownField(all, field), field).toBeTruthy();
		}
		expect(shownField(stop(), 'position')).toBeNull();
		expect(shownField(stop(), 'coupon')).toBeNull();
	});
});

it('coordinates have at most six decimals and no exponent', () => {
	const at = (latitude: number, longitude: number) =>
		positionOf({ latitude, longitude } as GeolocationCoordinates);
	expect(at(1.23456789, -2.5)).toEqual({ lat: '1.234568', lon: '-2.5' });
	expect(at(0.0000001, -0.0000001)).toEqual({ lat: '0', lon: '0' });
	expect(at(10, 100)).toEqual({ lat: '10', lon: '100' });
});
