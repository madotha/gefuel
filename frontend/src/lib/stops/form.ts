import type { CreateFuelStop, FuelStop, FuelType, VehicleSummary } from '#lib/api/client.ts';
import {
	compare,
	computePricing,
	convertToVehicle,
	dec,
	decimalPlaces,
	formatDecimal,
	parseDecimal,
	validateFxRate,
	validatePricing,
	type Decimal,
	type PriceEntry,
	type Pricing,
	type PricingInput
} from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { amountText, decimalText, editableNumber } from '#lib/number.ts';

/** The form of a fuel stop as typed: for a new stop and for editing one. */
export interface StopValues {
	volume_l: string;
	price_entry: 'total' | 'unit';
	/** Both prices keep what was typed; only the one `price_entry` names is sent. */
	pump_total: string;
	pump_price_per_l: string;
	odometer_km: string;
	odometer_unknown: boolean;
	is_full: boolean;
	coupon: boolean;
	coupon_per_l: string;
	/** `YYYY-MM-DDTHH:mm`, the clock on the wall. */
	occurred_at: string;
	currency: string;
	/** Empty: the server finds it. */
	fx_rate: string;
	/** Editing: gives up the stored rate for the ECB's of the stop's date. */
	fx_refresh: boolean;
	/** Empty: calculated. */
	paid_total: string;
	missed_previous: boolean;
	/** Empty: the vehicle's. */
	fuel_type: string;
	/** The name of another fuel; sent only with `other`. */
	fuel_type_other: string;
	station_name: string;
	/**
	 * The station's coordinates as the API writes them, both or neither. They come from a picked station or from the
	 * device's location; typing another name drops them (see `StationField`).
	 */
	station_lat: string;
	station_lon: string;
	/** Separated by commas. */
	tags: string;
	note: string;
}
export type StopField = keyof StopValues;

const two = (value: number) => String(value).padStart(2, '0');

/** The local time as a `datetime-local` input takes it. */
export const localTime = (at: Date): string =>
	`${localDate(at)}T${two(at.getHours())}:${two(at.getMinutes())}`;

export const localDate = (at: Date): string =>
	`${String(at.getFullYear()).padStart(4, '0')}-${two(at.getMonth() + 1)}-${two(at.getDate())}`;

/** A typed local time with this device's offset on that day (RFC 3339), or null when it is none. */
export function withOffset(local: string): string | null {
	const at = new Date(local);
	if (local === '' || Number.isNaN(at.getTime())) return null;
	const offset = -at.getTimezoneOffset();
	const size = Math.abs(offset);
	return `${localTime(at)}:00${offset < 0 ? '-' : '+'}${two(Math.floor(size / 60))}:${two(size % 60)}`;
}

export const emptyStop = (currency: string, now: Date): StopValues => ({
	volume_l: '',
	price_entry: 'total',
	pump_total: '',
	pump_price_per_l: '',
	odometer_km: '',
	odometer_unknown: false,
	is_full: true,
	coupon: false,
	coupon_per_l: '',
	occurred_at: localTime(now),
	currency,
	fx_rate: '',
	fx_refresh: false,
	paid_total: '',
	missed_previous: false,
	fuel_type: '',
	fuel_type_other: '',
	station_name: '',
	station_lat: '',
	station_lon: '',
	tags: '',
	note: ''
});

/** What a stop and the request for one have in common. */
type Typed = Pick<
	FuelStop,
	| 'volume_l'
	| 'price_entry'
	| 'is_full'
	| 'occurred_at'
	| 'missed_previous'
	| 'fuel_type'
	| 'fuel_type_other'
	| 'station_name'
	| 'station_lat'
	| 'station_lon'
	| 'tags'
	| 'note'
	| 'odometer_km'
	| 'coupon_per_l'
	| 'currency'
> & {
	pump_total?: string | null;
	pump_price_per_l?: string | null;
	/** Only a typed one. */
	paid_total?: string | null;
	/** Only a typed one. */
	fx_rate?: string | null;
};

function valuesOf(stop: Typed): StopValues {
	const number = (value: string | null | undefined) => (value ? editableNumber(value) : '');
	return {
		volume_l: number(stop.volume_l),
		price_entry: stop.price_entry,
		pump_total: stop.price_entry === 'total' ? number(stop.pump_total) : '',
		pump_price_per_l: stop.price_entry === 'unit' ? number(stop.pump_price_per_l) : '',
		odometer_km: number(stop.odometer_km),
		odometer_unknown: stop.odometer_km == null,
		is_full: stop.is_full,
		coupon: stop.coupon_per_l != null,
		coupon_per_l: number(stop.coupon_per_l),
		occurred_at: stop.occurred_at.slice(0, 16),
		currency: stop.currency,
		fx_rate: number(stop.fx_rate),
		fx_refresh: false,
		paid_total: number(stop.paid_total),
		missed_previous: stop.missed_previous,
		fuel_type: stop.fuel_type ?? '',
		fuel_type_other: stop.fuel_type_other ?? '',
		station_name: stop.station_name ?? '',
		station_lat: stop.station_lat && stop.station_lon ? stop.station_lat : '',
		station_lon: stop.station_lat && stop.station_lon ? stop.station_lon : '',
		tags: stop.tags.join(', '),
		note: stop.note ?? ''
	};
}

/** A stored stop in the form (its time as it was entered). */
export const valuesOfStop = (stop: FuelStop): StopValues =>
	valuesOf({
		...stop,
		fx_rate: stop.fx_source === 'manual' ? stop.fx_rate : null,
		paid_total: stop.paid_entry === 'typed' ? stop.paid_total : null
	});

/** The request for a stop, back in the form: saved again without a change it is the same request. */
export const valuesOfBody = (body: CreateFuelStop, vehicleCurrency: string): StopValues =>
	valuesOf({
		...body,
		currency: body.currency ?? vehicleCurrency,
		is_full: body.is_full ?? true,
		missed_previous: body.missed_previous ?? false,
		tags: body.tags ?? []
	});

/** Whether anything differs from what the form started with. */
export const isTouched = (values: StopValues, start: StopValues): boolean =>
	(Object.keys(start) as StopField[]).some((field) => values[field] !== start[field]);

export const currencyOf = (values: StopValues): string => values.currency.trim().toUpperCase();

export const tagsOf = (values: StopValues): string[] =>
	values.tags
		.split(',')
		.map((tag) => tag.trim())
		.filter(Boolean);

const amount = (typed: string): Decimal | null => {
	const text = amountText(typed);
	return text === null ? null : parseDecimal(text);
};

/** The odometer as a decimal; null when it is unknown or not readable (yet). */
export function odometerOf(values: StopValues): Decimal | null {
	if (values.odometer_unknown) return null;
	const text = decimalText(values.odometer_km);
	return text === null ? null : parseDecimal(text);
}

export interface Preview {
	pumpTotal: string;
	pricePerL: string;
	/** Null while the coupon or the typed amount cannot be used. */
	paid: string | null;
	/** `paid` in the vehicle's currency; only for another currency with a rate in the form. */
	paidVehicle: string | null;
}

function priceEntry(values: StopValues): PriceEntry | null {
	const kind = values.price_entry;
	const value = amount(kind === 'total' ? values.pump_total : values.pump_price_per_l);
	return value === null ? null : { kind, value };
}

function pricingInput(values: StopValues): PricingInput | null {
	const volumeL = amount(values.volume_l);
	const price = priceEntry(values);
	const couponPerL = values.coupon ? amount(values.coupon_per_l) : null;
	const paid = values.paid_total.trim() === '' ? null : amount(values.paid_total);
	if (volumeL === null || price === null) return null;
	if (values.coupon && couponPerL === null) return null;
	if (values.paid_total.trim() !== '' && paid === null) return null;
	return {
		volumeL,
		price,
		couponPerL,
		paid: paid === null ? { kind: 'calculated' } : { kind: 'typed', value: paid },
		currencyDecimals: currencyDecimals(currencyOf(values))
	};
}

/** What the server will calculate from what is typed so far; null while litres or price are missing. */
export function preview(values: StopValues, vehicleCurrency: string): Preview | null {
	const plain = pricingInput({ ...values, coupon: false, paid_total: '' });
	if (plain === null) return null;
	const pump = computePricing(plain);
	if (!pump.ok) return null;
	const input = pricingInput(values);
	const full = input === null ? null : computePricing(input);
	const pricing: Pricing | null = full?.ok ? full.value : null;
	const paid = pricing?.paidTotal ?? null;
	const rate = currencyOf(values) === vehicleCurrency ? null : amount(values.fx_rate);
	const usable = paid !== null && rate !== null && validateFxRate(rate) === null;
	const decimals = currencyDecimals(currencyOf(values));
	const money = (value: Decimal) => formatDecimal(padTo(value, decimals));
	return {
		pumpTotal: money(pump.value.pumpTotal),
		pricePerL: formatDecimal(padTo(pump.value.pumpPricePerL, 3)),
		paid: paid === null ? null : money(paid),
		paidVehicle: usable
			? formatDecimal(convertToVehicle(paid, rate, currencyDecimals(vehicleCurrency)))
			: null
	};
}

const padTo = (value: Decimal, scale: number): Decimal =>
	value.scale >= scale ? value : { units: value.units * 10n ** BigInt(scale - value.scale), scale };

/** What a stop is created with; an edit takes the same fields and adds the version. */
export type StopBody = Required<Omit<CreateFuelStop, 'id' | 'currency'>> & { currency: string };

export interface StopContext {
	vehicleCurrency: string;
	now: Date;
	/**
	 * The instant as it was sent or stored before. While the time in the form still says the same it is sent again as
	 * it was: a repeat stays a repeat, and an edit does not move a stop entered with seconds or in another time zone.
	 */
	exactAt?: string | null;
}

export type CheckedStop =
	{ body: StopBody; errors: null } | { body: null; errors: Record<string, string> };

const ODOMETER_LIMIT = dec('10000000');
const DAY_MS = 86_400_000;

/** The body for the API, or the fields that cannot be sent (codes like the server's). The server checks the rest. */
export function checkStop(values: StopValues, context: StopContext): CheckedStop {
	const errors: Record<string, string> = {};
	const read = (field: StopField, wanted: boolean): Decimal | null => {
		const typed = String(values[field]);
		if (typed.trim() === '') {
			if (wanted) errors[field] = 'required';
			return null;
		}
		const value = amount(typed);
		if (value === null) errors[field] = 'invalid_number';
		return value;
	};
	const currency = currencyOf(values);
	if (currency === '') errors.currency = 'required';
	const byTotal = values.price_entry === 'total';
	const priceField = byTotal ? 'pump_total' : 'pump_price_per_l';
	const volume = read('volume_l', true);
	const price = read(priceField, true);
	const coupon = values.coupon ? read('coupon_per_l', true) : null;
	const paid = read('paid_total', false);
	const one = dec('1');
	const input: PricingInput = {
		volumeL: volume ?? one,
		price: { kind: values.price_entry, value: price ?? one },
		couponPerL: coupon,
		paid: paid === null ? { kind: 'calculated' } : { kind: 'typed', value: paid },
		currencyDecimals: currencyDecimals(currency)
	};
	const readable = volume !== null && price !== null && Object.keys(errors).length === 0;
	const result = readable ? computePricing(input) : null;
	const found = result === null ? validatePricing(input) : result.ok ? [] : result.errors;
	for (const { field, code } of found) errors[visibleField(field, values)] ??= code;

	let odometer: Decimal | null = null;
	if (!values.odometer_unknown) {
		odometer = odometerOf(values);
		if (values.odometer_km.trim() === '') errors.odometer_km = 'required';
		else if (odometer === null) errors.odometer_km = 'invalid_number';
		else if (compare(odometer, ODOMETER_LIMIT) >= 0) errors.odometer_km = 'out_of_range';
		else if (decimalPlaces(odometer) > 1) errors.odometer_km = 'too_many_decimals';
	}

	const foreign = currency !== context.vehicleCurrency;
	const rate = foreign ? read('fx_rate', false) : null;
	const wrongRate = rate === null ? null : validateFxRate(rate);
	if (wrongRate) errors.fx_rate = wrongRate.code;

	const kept = context.exactAt?.slice(0, 16) === values.occurred_at ? context.exactAt : null;
	const at = kept ?? withOffset(values.occurred_at);
	if (at === null) errors.occurred_at = 'required';
	else if (Date.parse(at) > context.now.getTime() + DAY_MS) errors.occurred_at = 'out_of_range';

	if (at === null || volume === null || price === null || Object.keys(errors).length > 0) {
		return { body: null, errors };
	}
	const text = (value: Decimal | null) => (value === null ? null : formatDecimal(value));
	return {
		body: {
			occurred_at: at,
			odometer_km: text(odometer),
			is_full: values.is_full,
			missed_previous: values.missed_previous,
			volume_l: formatDecimal(volume),
			price_entry: values.price_entry,
			pump_total: byTotal ? text(price) : null,
			pump_price_per_l: byTotal ? null : text(price),
			coupon_per_l: text(coupon),
			paid_entry: paid === null ? 'calculated' : 'typed',
			paid_total: text(paid),
			currency,
			fx_rate: text(rate),
			fuel_type: (values.fuel_type || null) as FuelType | null,
			fuel_type_other: (values.fuel_type === 'other' && values.fuel_type_other.trim()) || null,
			station_name: values.station_name.trim() || null,
			// Both or neither, as typed before: a repeated send must be the same request.
			...pinOf(values),
			tags: tagsOf(values),
			note: values.note.trim() || null
		},
		errors: null
	};
}

/** The coordinates for the API: both, or none when one is missing. */
export function pinOf(values: Pick<StopValues, 'station_lat' | 'station_lon'>): {
	station_lat: string | null;
	station_lon: string | null;
} {
	const lat = values.station_lat.trim();
	const lon = values.station_lon.trim();
	return lat && lon
		? { station_lat: lat, station_lon: lon }
		: { station_lat: null, station_lon: null };
}

/** A rejected derived price is shown at the price that was typed. */
export function visibleField(field: string, values: StopValues): string {
	if (field === 'pump_total' || field === 'pump_price_per_l') {
		return values.price_entry === 'total' ? 'pump_total' : 'pump_price_per_l';
	}
	return field;
}

/** The fields below "more details": a rejected or filled one opens them. The station is not among them. */
export const moreFields: readonly StopField[] = [
	'currency',
	'fx_rate',
	'paid_total',
	'odometer_unknown',
	'missed_previous',
	'fuel_type',
	'fuel_type_other',
	'tags',
	'note'
];

const COUPON_DEFAULT = '0.05';

/** The coupon a switched-on coupon starts with: the vehicle's last one in this currency, else 0.05. */
export function couponStart(
	summary: Pick<VehicleSummary, 'last_coupon_per_l' | 'last_coupon_currency'> | null,
	currency: string
): string {
	const last = summary?.last_coupon_currency === currency ? summary.last_coupon_per_l : null;
	return editableNumber(last ?? COUPON_DEFAULT);
}
