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
	currencyOf,
	isTouched,
	tagsOf,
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

/** A stored stop as it is edited: the form's fields and the station's coordinates next to them. */
export interface EditValues {
	form: StopValues;
	position: Position | null;
}

export const editOf = (stop: FuelStop): EditValues => ({
	form: valuesOfStop(stop),
	position:
		stop.station_lat && stop.station_lon ? { lat: stop.station_lat, lon: stop.station_lon } : null
});

const positionText = (position: Position | null): string =>
	position === null ? '' : `${position.lat} ${position.lon}`;

export const isEdited = (values: EditValues, start: EditValues): boolean =>
	isTouched(values.form, start.form) ||
	positionText(values.position) !== positionText(start.position);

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
	price: ['price_entry', 'pump_total', 'pump_price_per_l'],
	odometer: ['odometer_km', 'odometer_unknown'],
	is_full: ['is_full'],
	coupon: ['coupon', 'coupon_per_l'],
	occurred_at: ['occurred_at'],
	currency: ['currency', 'fx_rate'],
	paid_total: ['paid_total'],
	missed_previous: ['missed_previous'],
	fuel_type: ['fuel_type', 'fuel_type_other'],
	station_name: ['station_name'],
	position: [],
	tags: ['tags'],
	note: ['note']
} as const satisfies Record<string, readonly StopField[]>;
export type EditField = keyof typeof editFields;
const allFields = Object.keys(editFields) as EditField[];

function canonical(field: EditField, { form, position }: EditValues): string {
	switch (field) {
		case 'price':
			return form.price_entry === 'total'
				? `total ${amount(form.pump_total)}`
				: `unit ${amount(form.pump_price_per_l)}`;
		case 'odometer':
			return form.odometer_unknown
				? 'unknown'
				: plain(decimalText(form.odometer_km) ?? form.odometer_km.trim());
		case 'coupon':
			return form.coupon ? amount(form.coupon_per_l) : '';
		case 'currency':
			return `${currencyOf(form)} ${amount(form.fx_rate)}`;
		case 'fuel_type':
			return `${form.fuel_type} ${form.fuel_type === 'other' ? form.fuel_type_other.trim() : ''}`;
		case 'position':
			return positionText(position);
		case 'tags':
			return tagsOf(form).join(',');
		case 'volume_l':
		case 'paid_total':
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
	const values: EditValues = { form: { ...typed.form }, position: typed.position };
	const merged: MergedEdit = { values, kept: [], taken: [], same: true };
	for (const field of allFields) {
		const now = canonical(field, current);
		const mine = canonical(field, typed);
		if (mine === now) continue;
		merged.same = false;
		if (mine === canonical(field, base)) {
			if (field === 'position') values.position = current.position;
			const parts: Partial<Record<StopField, unknown>> = values.form;
			for (const part of editFields[field]) parts[part] = current.form[part];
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
	const rateKept =
		body.currency === stored.currency && amount(values.form.fx_rate) === amount(start.fx_rate);
	return {
		...rest,
		// Left out, the stop keeps its rate and where it came from.
		...(rateKept || fx_rate === null ? {} : { fx_rate }),
		// A tag with a comma in it (from the API) is one tag as long as nobody touches the tags.
		tags: values.form.tags === start.tags ? stored.tags : body.tags,
		station_lat: values.position?.lat ?? null,
		station_lon: values.position?.lon ?? null,
		version: stored.version
	};
}

/** A rate that was typed before and is empty now: the server would silently keep the old one. */
export const rateMissing = (
	values: EditValues,
	stored: FuelStop,
	vehicleCurrency: string
): boolean =>
	stored.fx_source === 'manual' &&
	currencyOf(values.form) === stored.currency &&
	stored.currency !== vehicleCurrency &&
	values.form.fx_rate.trim() === '';

export const editLabel: Record<EditField, () => string> = {
	volume_l: m.stop_litres,
	price: m.detail_price,
	odometer: m.stop_odometer,
	is_full: m.detail_fill,
	coupon: m.stop_coupon_per_l,
	occurred_at: m.stop_date,
	currency: m.stop_currency,
	paid_total: m.stop_paid_typed,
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
			return stop.price_entry === 'total'
				? `${formatExact(stop.pump_total)} ${stop.currency}`
				: `${formatExact(stop.pump_price_per_l)} ${stop.currency}/${m.unit_litre()}`;
		case 'odometer':
			return stop.odometer_km ? `${formatNumber(stop.odometer_km)} km` : m.detail_unknown();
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
		case 'paid_total':
			return stop.paid_entry === 'typed'
				? `${formatExact(stop.paid_total)} ${stop.currency}`
				: null;
		case 'missed_previous':
			return stop.missed_previous ? m.detail_missed_value() : m.detail_missed_none();
		case 'fuel_type':
			return stop.fuel_type ? fuelName(stop.fuel_type, stop.fuel_type_other) : null;
		case 'position': {
			const { position } = editOf(stop);
			return position && shownPosition(position);
		}
		case 'tags':
			return stop.tags.join(', ') || null;
		case 'station_name':
		case 'note':
			return stop[field] ?? null;
	}
}
