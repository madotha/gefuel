import type { CreateFuelStop, FuelStop, FuelType, VehicleSummary } from '#lib/api/client.ts';
import {
	compare,
	computePricing,
	convertToVehicle,
	dec,
	decimalPlaces,
	formatDecimal,
	isPositive,
	paidTotalWithCoupon,
	parseDecimal,
	pumpTotalBeforeCoupon,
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
	/** With `total`: what the receipt says was paid, after the discount. */
	paid: string;
	/** With `total`, optional: before rounding at the till, after the discount. Empty: the same as `paid`. */
	effective: string;
	/**
	 * Not an input: the total before the discount of the stop or draft the form started with. It is sent again as long as
	 * it belongs to the amounts above, so saving without a change changes nothing, not even by half a cent.
	 */
	pump_total: string;
	/** With `unit`. */
	pump_price_per_l: string;
	odometer_km: string;
	odometer_unknown: boolean;
	/** The trip meters, optional; compared with the odometer in trips.ts. */
	trip_a_km: string;
	trip_b_km: string;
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
	/** With `unit`, optional: what the receipt says was paid. Empty: calculated. */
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
	/** The station of OpenStreetMap, when it was taken over from the map; goes with the coordinates. */
	station_osm_id: string;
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
	paid: '',
	effective: '',
	pump_total: '',
	pump_price_per_l: '',
	odometer_km: '',
	odometer_unknown: false,
	trip_a_km: '',
	trip_b_km: '',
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
	station_osm_id: '',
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
	trip_a_km?: string | null;
	trip_b_km?: string | null;
	station_osm_id?: string | null;
	pump_total?: string | null;
	pump_price_per_l?: string | null;
	/** Only a typed one. */
	paid_total?: string | null;
	/** Only a typed one. */
	fx_rate?: string | null;
};

/** The amount after the discount for a total before it, as an input; empty when it cannot be calculated. */
function afterDiscount(
	pumpTotal: string,
	volumeL: string,
	couponPerL: string | null,
	currency: string
): string {
	const [total, volume] = [amount(pumpTotal), amount(volumeL)];
	const coupon = couponPerL === null ? null : amount(couponPerL);
	if (couponPerL === null) return total === null ? pumpTotal : editableNumber(formatDecimal(total));
	if (total === null || volume === null || coupon === null) return '';
	const after = paidTotalWithCoupon(total, volume, coupon, currencyDecimals(currency));
	return isPositive(after) ? editableNumber(formatDecimal(after)) : '';
}

/** The amounts of a stored stop as the form asks for them. */
function pricesOf(stop: Typed): Pick<StopValues, 'paid' | 'effective' | 'paid_total'> {
	const paid = stop.paid_total ? editableNumber(stop.paid_total) : '';
	if (stop.price_entry === 'unit') return { paid: '', effective: '', paid_total: paid };
	const effective = afterDiscount(
		stop.pump_total ?? '',
		stop.volume_l,
		stop.coupon_per_l ?? null,
		stop.currency
	);
	return { paid: paid || effective, effective: paid ? effective : '', paid_total: '' };
}

/**
 * A draft of 0.6.1 or older: its `pump_total` was typed, as the total before the discount, and the form asks for the
 * amount after it. What cannot be calculated has to be typed again; it is never taken for something else.
 */
export function fromOlderForm(old: StopValues): StopValues {
	const effective = afterDiscount(
		old.pump_total,
		old.volume_l,
		old.coupon ? old.coupon_per_l : null,
		currencyOf(old)
	);
	if (old.price_entry === 'unit') return { ...old, paid: effective, effective: '' };
	const paid = old.paid_total;
	return { ...old, paid: paid || effective, effective: paid ? effective : '', paid_total: '' };
}

function valuesOf(stop: Typed): StopValues {
	const number = (value: string | null | undefined) => (value ? editableNumber(value) : '');
	return {
		volume_l: number(stop.volume_l),
		price_entry: stop.price_entry,
		...pricesOf(stop),
		pump_total: stop.price_entry === 'total' ? number(stop.pump_total) : '',
		pump_price_per_l: stop.price_entry === 'unit' ? number(stop.pump_price_per_l) : '',
		odometer_km: number(stop.odometer_km),
		odometer_unknown: stop.odometer_km == null,
		trip_a_km: number(stop.trip_a_km),
		trip_b_km: number(stop.trip_b_km),
		is_full: stop.is_full,
		coupon: stop.coupon_per_l != null,
		coupon_per_l: number(stop.coupon_per_l),
		occurred_at: stop.occurred_at.slice(0, 16),
		currency: stop.currency,
		fx_rate: number(stop.fx_rate),
		fx_refresh: false,
		missed_previous: stop.missed_previous,
		fuel_type: stop.fuel_type ?? '',
		fuel_type_other: stop.fuel_type_other ?? '',
		station_name: stop.station_name ?? '',
		station_lat: stop.station_lat && stop.station_lon ? stop.station_lat : '',
		station_lon: stop.station_lat && stop.station_lon ? stop.station_lon : '',
		station_osm_id: stop.station_osm_id ?? '',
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

export const currencyOf = (values: Pick<StopValues, 'currency'>): string =>
	values.currency.trim().toUpperCase();

export const tagsOf = (values: StopValues): string[] =>
	values.tags
		.split(',')
		.map((tag) => tag.trim())
		.filter(Boolean);

const amount = (typed: string): Decimal | null => {
	const text = amountText(typed);
	return text === null ? null : parseDecimal(text);
};

/**
 * The fuel was free: 0 as the price. Then there is no discount, whatever still stands in those fields (it may be on by default). 0 paid beside an effective price is something else: a voucher for all of it.
 */
export function isFreeStop(values: StopValues): boolean {
	const zero = (typed: string) => amount(typed)?.units === 0n;
	return values.price_entry === 'unit'
		? zero(values.pump_price_per_l)
		: zero(values.paid) && (values.effective.trim() === '' || zero(values.effective));
}
/** Without the fields that a free stop does not have. */
const plainIfFree = (values: StopValues): StopValues =>
	isFreeStop(values)
		? {
				...values,
				coupon: false,
				effective: '',
				pump_total: '',
				// Something typed there is not dropped without a word: the check refuses it.
				paid_total: amount(values.paid_total)?.units === 0n ? '' : values.paid_total
			}
		: values;

/** Whether litres, price, discount, currency and amount paid are the same in both ("50" and "50,0" are). */
export function sameAmounts(a: StopValues, b: StopValues): boolean {
	const typed = (values: StopValues): string[] => [
		values.volume_l,
		...(values.price_entry === 'total'
			? [values.paid, values.effective]
			: [values.pump_price_per_l, values.paid_total]),
		values.coupon ? values.coupon_per_l : ''
	];
	const others = typed(b);
	return (
		a.price_entry === b.price_entry &&
		currencyOf(a) === currencyOf(b) &&
		typed(a).every((text, i) => {
			const [x, y] = [amount(text), amount(others[i])];
			return x === null || y === null ? text.trim() === others[i].trim() : compare(x, y) === 0;
		})
	);
}

/** The odometer as a decimal; null when it is unknown or not readable (yet). */
export function odometerOf(values: StopValues): Decimal | null {
	if (values.odometer_unknown) return null;
	const text = decimalText(values.odometer_km);
	return text === null ? null : parseDecimal(text);
}

export interface Preview {
	/** Before the discount. */
	pumpTotal: string;
	pricePerL: string;
	/** After the discount, before rounding at the till. Null like `paid`. */
	effective: string | null;
	/** Null while the coupon or the typed amount cannot be used. */
	paid: string | null;
	/** `paid` in the vehicle's currency; only for another currency with a rate in the form. */
	paidVehicle: string | null;
}

/** The total before the discount for an amount after it: the one the form started with, if it still fits. */
function pumpTotalFor(
	values: StopValues,
	after: Decimal,
	volumeL: Decimal,
	couponPerL: Decimal | null
): Decimal {
	const decimals = currencyDecimals(currencyOf(values));
	const kept = amount(values.pump_total);
	const fits =
		kept !== null && compare(paidTotalWithCoupon(kept, volumeL, couponPerL, decimals), after) === 0;
	return fits ? kept : pumpTotalBeforeCoupon(after, volumeL, couponPerL, decimals);
}

/** What the server is told, or null while something of it cannot be read. */
function pricingInput(typed: StopValues): PricingInput | null {
	const values = plainIfFree(typed);
	const volumeL = amount(values.volume_l);
	const couponPerL = values.coupon ? amount(values.coupon_per_l) : null;
	if (volumeL === null || (values.coupon && couponPerL === null)) return null;
	const input = (price: PriceEntry, typedPaid: Decimal | null): PricingInput => ({
		volumeL,
		price,
		couponPerL,
		paid: typedPaid === null ? { kind: 'calculated' } : { kind: 'typed', value: typedPaid },
		currencyDecimals: currencyDecimals(currencyOf(values))
	});
	const second = values.price_entry === 'total' ? values.effective : values.paid_total;
	const optional = amount(second);
	if (second.trim() !== '' && optional === null) return null;
	if (values.price_entry === 'unit') {
		const value = amount(values.pump_price_per_l);
		return value === null ? null : input({ kind: 'unit', value }, optional);
	}
	const paid = amount(values.paid);
	if (paid === null) return null;
	const value = pumpTotalFor(values, optional ?? paid, volumeL, couponPerL);
	return input({ kind: 'total', value }, optional === null ? null : paid);
}

/** What the server will calculate from what is typed so far; null while litres or price are missing. */
export function preview(values: StopValues, vehicleCurrency: string): Preview | null {
	const input = pricingInput(values);
	const full = input === null ? null : computePricing(input);
	let pricing: Pricing | null = full?.ok ? full.value : null;
	const paid = pricing?.paidTotal ?? null;
	if (pricing === null && values.price_entry === 'unit') {
		// The total at the pump does not wait for the discount.
		const plain = pricingInput({ ...values, coupon: false, paid_total: '' });
		const pump = plain === null ? null : computePricing(plain);
		pricing = pump?.ok ? pump.value : null;
	}
	if (pricing === null) return null;
	const rate = currencyOf(values) === vehicleCurrency ? null : amount(values.fx_rate);
	const usable = paid !== null && rate !== null && validateFxRate(rate) === null;
	const decimals = currencyDecimals(currencyOf(values));
	const money = (value: Decimal) => formatDecimal(padTo(value, decimals));
	const effective =
		paid === null || input === null
			? null
			: paidTotalWithCoupon(pricing.pumpTotal, input.volumeL, input.couponPerL, decimals);
	return {
		pumpTotal: money(pricing.pumpTotal),
		pricePerL: formatDecimal(padTo(pricing.pumpPricePerL, 3)),
		effective: effective === null ? null : money(effective),
		paid: paid === null ? null : money(paid),
		paidVehicle: usable
			? formatDecimal(convertToVehicle(paid, rate, currencyDecimals(vehicleCurrency)))
			: null
	};
}

const padTo = (value: Decimal, scale: number): Decimal =>
	value.scale >= scale ? value : { units: value.units * 10n ** BigInt(scale - value.scale), scale };

type Trips = 'trip_a_km' | 'trip_b_km';

/**
 * What a stop is created with; an edit takes the same fields and adds the version. A trip meter is in it only with a
 * value: an edit has to say that one is empty (`tripsOf`). The station's OSM ID only when it was picked on the map.
 */
export type StopBody = Required<
	Omit<CreateFuelStop, 'id' | 'currency' | 'station_osm_id' | Trips>
> &
	Pick<CreateFuelStop, 'station_osm_id' | Trips> & { currency: string };

/** The trip meters for an edit: left out, the server would keep the old ones. */
export const tripsOf = (body: StopBody): Record<Trips, string | null> => ({
	trip_a_km: body.trip_a_km ?? null,
	trip_b_km: body.trip_b_km ?? null
});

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
const TRIP_LIMIT = dec('1000000');
const DAY_MS = 86_400_000;

/** The body for the API, or the fields that cannot be sent (codes like the server's). The server checks the rest. */
export function checkStop(typed: StopValues, context: StopContext): CheckedStop {
	const values = plainIfFree(typed);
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
	const volume = read('volume_l', true);
	const coupon = values.coupon ? read('coupon_per_l', true) : null;
	const one = dec('1');
	// Both amounts of the receipt are checked as typed: the sum with the discount would hide a zero or a decimal too many.
	const receipt = (field: 'paid' | 'effective', wanted: boolean): Decimal | null => {
		const value = read(field, wanted);
		if (value === null) return null;
		const [wrong] = validatePricing({
			volumeL: one,
			price: { kind: 'total', value },
			couponPerL: null,
			paid: { kind: 'calculated' },
			currencyDecimals: currencyDecimals(currency)
		});
		if (wrong) errors[field] = wrong.code;
		// 0 as the price is free fuel; beside an amount paid it is a slip.
		else if (field === 'effective' && !isPositive(value)) errors[field] = 'not_positive';
		return value;
	};
	let price: Decimal | null;
	let paid: Decimal | null;
	if (byTotal) {
		const [total, effective] = [receipt('paid', true), receipt('effective', false)];
		const after = effective ?? total;
		price = after === null || volume === null ? after : pumpTotalFor(values, after, volume, coupon);
		paid = effective === null ? null : total;
	} else {
		price = read('pump_price_per_l', true);
		paid = read('paid_total', false);
	}
	// "0,00" is sent like "0".
	if (price?.units === 0n) price = dec('0');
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

	const kilometres = (field: 'odometer_km' | Trips, limit: Decimal): Decimal | null => {
		const typed = decimalText(values[field]);
		const km = typed === null ? null : parseDecimal(typed);
		if (km === null) errors[field] = 'invalid_number';
		else if (compare(km, limit) >= 0) errors[field] = 'out_of_range';
		else if (decimalPlaces(km) > 1) errors[field] = 'too_many_decimals';
		return km;
	};
	let odometer: Decimal | null = null;
	if (!values.odometer_unknown) {
		if (values.odometer_km.trim() === '') errors.odometer_km = 'required';
		else odometer = kilometres('odometer_km', ODOMETER_LIMIT);
	}
	const trip = (field: Trips) =>
		values[field].trim() === '' ? null : kilometres(field, TRIP_LIMIT);
	const [tripA, tripB] = [trip('trip_a_km'), trip('trip_b_km')];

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
			...(osmIdOf(values) && { station_osm_id: osmIdOf(values) }),
			tags: tagsOf(values),
			note: values.note.trim() || null,
			...(tripA && { trip_a_km: formatDecimal(tripA) }),
			...(tripB && { trip_b_km: formatDecimal(tripB) })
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

/** The station of OpenStreetMap for the API: only with a name. */
export const osmIdOf = (
	values: Pick<StopValues, 'station_name' | 'station_osm_id'>
): string | null => (values.station_name.trim() && values.station_osm_id) || null;

/** The server's fields as the form shows them: a rejected derived price stands at what was typed. */
export function visibleField(field: string, values: StopValues): string {
	const byTotal = values.price_entry === 'total';
	switch (field) {
		case 'pump_total':
		case 'pump_price_per_l':
			if (!byTotal) return 'pump_price_per_l';
			return values.effective.trim() === '' ? 'paid' : 'effective';
		case 'paid_total':
			return byTotal ? 'paid' : field;
	}
	return field;
}

const COUPON_DEFAULT = '0.05';

/** The coupon a switched-on coupon starts with: the vehicle's last one in this currency, else 0.05. */
export function couponStart(
	summary: Pick<VehicleSummary, 'last_coupon_per_l' | 'last_coupon_currency'> | null,
	currency: string
): string {
	const last = summary?.last_coupon_currency === currency ? summary.last_coupon_per_l : null;
	return editableNumber(last ?? COUPON_DEFAULT);
}
