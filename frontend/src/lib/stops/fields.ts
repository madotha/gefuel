import type { Me } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { currencyOf, type StopField, type StopValues } from './form.ts';

/**
 * Where a field of the form stands: always in view, below "more details", or not at all. Every user chooses, for all
 * vehicles; the account holds only what differs from the standard. The server has the same list (`form_fields.rs`).
 */
export type Place = 'form' | 'more' | 'hidden';

interface Field {
	name: () => string;
	/** Where it stands for whoever chose nothing. */
	standard: Place;
	/** Why it cannot be hidden; only fields with a reason have one. */
	stays?: () => string;
	/** Its inputs: an error in one of them brings the field up. */
	inputs: readonly StopField[];
	/** Whether something is in it. */
	filled: (values: StopValues, vehicleCurrency: string) => boolean;
}

/** A new stop is now: only a time further away than this was entered by somebody. */
const NOW_MS = 5 * 60_000;

/** In the order of the form. Litres, price, odometer and full tank always stand in it. */
export const stopFields = {
	/** With a price per litre it is only calculated, and the amount paid can be typed next to it. */
	effective: {
		name: m.stop_effective,
		standard: 'hidden',
		inputs: ['effective', 'paid_total'],
		filled: (values) =>
			(values.price_entry === 'total' ? values.effective : values.paid_total) !== ''
	},
	trip_a: {
		name: m.stop_trip_a,
		standard: 'hidden',
		inputs: ['trip_a_km'],
		filled: (values) => values.trip_a_km !== ''
	},
	trip_b: {
		name: m.stop_trip_b,
		standard: 'hidden',
		inputs: ['trip_b_km'],
		filled: (values) => values.trip_b_km !== ''
	},
	station: {
		name: m.stop_station,
		standard: 'form',
		inputs: ['station_name', 'station_lat', 'station_lon', 'station_osm_id'],
		filled: (values) => values.station_name !== '' || values.station_lat !== ''
	},
	coupon: {
		name: m.stop_coupon,
		standard: 'form',
		inputs: ['coupon', 'coupon_per_l'],
		filled: (values) => values.coupon
	},
	date: {
		name: m.stop_date,
		standard: 'form',
		stays: m.fields_date_stays,
		inputs: ['occurred_at'],
		filled: (values) => !(Math.abs(Date.parse(values.occurred_at) - Date.now()) < NOW_MS)
	},
	currency: {
		name: m.fields_currency,
		standard: 'more',
		stays: m.fields_currency_stays,
		inputs: ['currency', 'fx_rate', 'fx_refresh'],
		filled: (values, vehicleCurrency) =>
			currencyOf(values) !== vehicleCurrency || values.fx_rate !== '' || values.fx_refresh
	},
	odometer_unknown: {
		name: m.stop_odometer_unknown,
		standard: 'more',
		stays: m.fields_mark_stays,
		inputs: ['odometer_unknown'],
		filled: (values) => values.odometer_unknown
	},
	missed_previous: {
		name: m.stop_missed,
		standard: 'more',
		stays: m.fields_mark_stays,
		inputs: ['missed_previous'],
		filled: (values) => values.missed_previous
	},
	fuel: {
		name: m.vehicle_fuel_type,
		standard: 'more',
		inputs: ['fuel_type', 'fuel_type_other'],
		filled: (values) => values.fuel_type !== ''
	},
	tags: {
		name: m.stop_tags,
		standard: 'more',
		inputs: ['tags'],
		filled: (values) => values.tags !== ''
	},
	note: {
		name: m.stop_note,
		standard: 'more',
		inputs: ['note'],
		filled: (values) => values.note !== ''
	}
} satisfies Record<string, Field>;

export type FieldKey = keyof typeof stopFields;
export type Places = Record<FieldKey, Place>;

export const fieldKeys = Object.keys(stopFields) as FieldKey[];
export const fieldOf = (key: FieldKey): Field => stopFields[key];

export const placesFor = (key: FieldKey): Place[] =>
	fieldOf(key).stays ? ['form', 'more'] : ['form', 'more', 'hidden'];

export const standardPlaces = (): Places =>
	Object.fromEntries(fieldKeys.map((key) => [key, fieldOf(key).standard])) as Places;

/**
 * The user's places. What this app does not know (a newer release was here) counts as the standard, and so does an
 * account that an older one stored on this device.
 */
export function placesOf(me: Pick<Me, 'form_fields'> | null | undefined): Places {
	const chosen: Record<string, unknown> =
		(me as Partial<Pick<Me, 'form_fields'>> | null | undefined)?.form_fields?.fuel_stop ?? {};
	const places = standardPlaces();
	for (const key of fieldKeys) {
		const place = placesFor(key).find((allowed) => allowed === chosen[key]);
		if (place) places[key] = place;
	}
	return places;
}

export const filledFields = (values: StopValues, vehicleCurrency: string): FieldKey[] =>
	fieldKeys.filter((key) => fieldOf(key).filled(values, vehicleCurrency));

/** The fields with an error among them, by the names of their inputs. */
export const fieldsWith = (errors: Record<string, string>): FieldKey[] =>
	fieldKeys.filter((key) => fieldOf(key).inputs.some((input) => input in errors));

/**
 * Where the fields really stand: one that would be hidden but has something to show (a value, an error) comes up below
 * "more details", which opens then. Nobody's value is out of sight.
 */
export const shownPlaces = (places: Places, needed: readonly FieldKey[]): Places =>
	Object.fromEntries(
		fieldKeys.map((key) => [
			key,
			places[key] === 'hidden' && needed.includes(key) ? 'more' : places[key]
		])
	) as Places;

/** What is folded away, for the line below "more details"; the standard has its own text. */
export function moreHint(places: Places): string {
	const standard = standardPlaces();
	const folded = fieldKeys.filter((key) => places[key] === 'more');
	const usual = fieldKeys.every((key) => (places[key] === 'more') === (standard[key] === 'more'));
	if (usual) return m.stop_more_hint();
	const names = folded
		.slice(0, 3)
		.map((key) => fieldOf(key).name())
		.join(', ');
	return folded.length > 3 ? m.stop_more_and({ names }) : names;
}
