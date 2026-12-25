import type { FuelStop, UpdateFuelStop } from '#lib/api/client.ts';
import {
	amountText,
	decimalText,
	editableNumber,
	formatNumber,
	formatWallTime
} from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import {
	checkStop,
	currencyOf,
	isTouched,
	osmIdOf,
	tagsOf,
	tripsOf,
	valuesOfStop,
	type StopBody,
	type StopField,
	type StopValues
} from '#lib/stops/form.ts';
import { fuelName } from '#lib/vehicles/vehicles.ts';
import { formatExact, formatLitres } from './stops.ts';

/** Decimal strings of the API. */
export interface Position {
	lat: string;
	lon: string;
}

/** A stored stop as it is edited: the form's fields, the station's coordinates among them. */
export type EditValues = StopValues;

export const editOf = (stop: FuelStop): EditValues => valuesOfStop(stop);

export const isEdited = (values: EditValues, start: EditValues): boolean =>
	isTouched(values, start);

const plain = (number: string): string =>
	number.includes('.') ? number.replace(/\.?0+$/, '') : number;
/** A typed amount as the server would store it, so "50" and "50,0" are the same. */
const amount = (typed: string): string => {
	const text = amountText(typed);
	return text === null ? typed.trim() : plain(text);
};

/** What the page compares and names after a conflict. Some are several inputs that only make sense together. */
export const editFields = {
	volume_l: ['volume_l'],
	price: ['price_entry', 'paid', 'effective', 'pump_price_per_l', 'paid_total'],
	odometer: ['odometer_km', 'odometer_unknown'],
	trip_a: ['trip_a_km'],
	trip_b: ['trip_b_km'],
	is_full: ['is_full'],
	coupon: ['coupon', 'coupon_per_l'],
	occurred_at: ['occurred_at'],
	currency: ['currency', 'fx_rate', 'fx_refresh'],
	missed_previous: ['missed_previous'],
	fuel_type: ['fuel_type', 'fuel_type_other'],
	station_name: ['station_name'],
	position: ['station_lat', 'station_lon', 'station_osm_id'],
	tags: ['tags'],
	note: ['note']
} as const satisfies Record<string, readonly StopField[]>;
export type EditField = keyof typeof editFields;
const allFields = Object.keys(editFields) as EditField[];

function canonical(field: EditField, form: EditValues): string {
	const km = (typed: string) => plain(decimalText(typed) ?? typed.trim());
	switch (field) {
		case 'price':
			return form.price_entry === 'total'
				? `total ${amount(form.paid)} ${amount(form.effective)}`
				: `unit ${amount(form.pump_price_per_l)} ${amount(form.paid_total)}`;
		case 'odometer':
			return form.odometer_unknown ? 'unknown' : km(form.odometer_km);
		case 'trip_a':
			return km(form.trip_a_km);
		case 'trip_b':
			return km(form.trip_b_km);
		case 'coupon':
			return form.coupon ? amount(form.coupon_per_l) : '';
		case 'currency':
			return `${currencyOf(form)} ${amount(form.fx_rate)}${form.fx_refresh ? ' refresh' : ''}`;
		case 'fuel_type':
			return `${form.fuel_type} ${form.fuel_type === 'other' ? form.fuel_type_other.trim() : ''}`;
		case 'position':
			return `${form.station_lat} ${form.station_lon} ${form.station_osm_id}`.trim();
		case 'tags':
			return tagsOf(form).join(',');
		case 'volume_l':
			return amount(form[field]);
		default:
			return String(form[field]).trim();
	}
}

export interface MergedEdit {
	/** For the form: what the user typed, and the current value where they changed nothing. */
	values: EditValues;
	/** Changed by both, differently: the form keeps what the user typed. */
	kept: EditField[];
	/** Changed elsewhere only: the form shows the current value now. */
	taken: EditField[];
	/** The stop is stored just as it was typed: an earlier attempt arrived without its answer. */
	same: boolean;
}

/**
 * After a version conflict: `base` is what the form started with, `typed` what is in it, `current` the stop as it is
 * now. Nothing typed is dropped, and nothing changed elsewhere is overwritten without being named.
 */
export function mergeEdit(base: EditValues, typed: EditValues, current: EditValues): MergedEdit {
	// Not an input: it counts only while it fits the amounts.
	const values: EditValues = { ...typed, pump_total: current.pump_total };
	const merged: MergedEdit = { values, kept: [], taken: [], same: true };
	for (const field of allFields) {
		const now = canonical(field, current);
		const mine = canonical(field, typed);
		if (mine === now) continue;
		merged.same = false;
		if (mine === canonical(field, base)) {
			const parts: Partial<Record<StopField, unknown>> = values;
			for (const part of editFields[field]) parts[part] = current[part];
			merged.taken.push(field);
		} else if (canonical(field, base) !== now) {
			merged.kept.push(field);
		}
	}
	return merged;
}

/**
 * The body of the edit: the form's fields, and what the form does not show or only as text. `stored`: the stop the
 * form started with.
 */
export function editBody(body: StopBody, values: EditValues, stored: FuelStop): UpdateFuelStop {
	const { fx_rate, ...rest } = body;
	const start = valuesOfStop(stored);
	const sameCurrency = body.currency === stored.currency;
	const rateKept = sameCurrency && amount(values.fx_rate) === amount(start.fx_rate);
	// Asked for, or a typed rate was emptied: without a word the server would keep the old one.
	const refresh = sameCurrency && fx_rate === null && (values.fx_refresh || !rateKept);
	return {
		...rest,
		...tripsOf(body),
		// Said in any case: left out, the server would keep the station while the place is the same.
		station_osm_id: osmIdOf(values),
		// Left out, the stop keeps its rate and where it came from.
		...(rateKept || fx_rate === null ? {} : { fx_rate }),
		...(refresh ? { refresh_fx_rate: true } : {}),
		// A tag with a comma in it (from the API) is one tag as long as nobody touches the tags.
		tags: values.tags === start.tags ? stored.tags : body.tags,
		version: stored.version
	};
}

/** The stop as it is, with or without the mark "a stop before this one is missing". Null: it has to go through the form. */
export function markBody(
	stop: FuelStop,
	vehicleCurrency: string,
	missed_previous: boolean
): UpdateFuelStop | null {
	const values = { ...valuesOfStop(stop), missed_previous };
	const checked = checkStop(values, {
		vehicleCurrency,
		now: new Date(),
		exactAt: stop.occurred_at
	});
	return checked.errors ? null : editBody(checked.body, values, stop);
}

export const editLabel: Record<EditField, () => string> = {
	volume_l: m.stop_litres,
	price: m.detail_price,
	odometer: m.stop_odometer,
	trip_a: m.stop_trip_a,
	trip_b: m.stop_trip_b,
	is_full: m.detail_fill,
	coupon: m.stop_coupon_per_l,
	occurred_at: m.stop_date,
	currency: m.stop_currency,
	missed_previous: m.detail_missed_label,
	fuel_type: m.vehicle_fuel_type,
	station_name: m.stop_station,
	position: m.detail_position,
	tags: m.stop_tags,
	note: m.stop_note
};

export const shownPosition = ({ lat, lon }: Position): string =>
	`${formatNumber(lat)} / ${formatNumber(lon)}`;

/** A field of the stored stop for the screen; null when it is empty. */
export function shownField(stop: FuelStop, field: EditField): string | null {
	switch (field) {
		case 'volume_l':
			return `${formatLitres(stop.volume_l)} ${m.unit_litre()}`;
		case 'price':
			return [
				...(stop.price_entry === 'unit'
					? [`${formatExact(stop.pump_price_per_l)} ${stop.currency}/${m.unit_litre()}`]
					: []),
				...(stop.price_entry === 'total' || stop.paid_entry === 'typed'
					? [`${formatExact(stop.paid_total)} ${stop.currency}`]
					: [])
			].join(', ');
		case 'odometer':
			return stop.odometer_km ? `${formatNumber(stop.odometer_km)} km` : m.detail_unknown();
		case 'trip_a':
			return stop.trip_a_km ? `${formatNumber(stop.trip_a_km)} km` : null;
		case 'trip_b':
			return stop.trip_b_km ? `${formatNumber(stop.trip_b_km)} km` : null;
		case 'is_full':
			return stop.is_full ? m.stop_full() : m.detail_partial();
		case 'coupon':
			return stop.coupon_per_l ? `${editableNumber(stop.coupon_per_l)} ${stop.currency}` : null;
		case 'occurred_at':
			return formatWallTime(stop.occurred_at);
		case 'currency':
			return stop.fx_source === 'manual'
				? `${stop.currency} (${formatNumber(stop.fx_rate)})`
				: stop.currency;
		case 'missed_previous':
			return stop.missed_previous ? m.detail_missed_value() : m.detail_missed_none();
		case 'fuel_type':
			return stop.fuel_type ? fuelName(stop.fuel_type, stop.fuel_type_other) : null;
		case 'position': {
			const { station_lat: lat, station_lon: lon } = valuesOfStop(stop);
			return lat && lon ? shownPosition({ lat, lon }) : null;
		}
		case 'tags':
			return stop.tags.join(', ') || null;
		case 'station_name':
		case 'note':
			return stop[field] ?? null;
	}
}
