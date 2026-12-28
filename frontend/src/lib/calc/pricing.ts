/**
 * Pricing and coupon of a fuel stop (concept/architecture.md, section 5, "Pricing and coupon").
 *
 * Mirrors `backend/crates/calc/src/pricing.rs` one to one; names are camelCase here, field
 * names and error codes are the same strings:
 *
 *   pricePerL            price_per_l             total / volume_l, 3 decimals
 *   totalFromPricePerL   total_from_price_per_l  volume_l x price_per_l, d decimals
 *   paidTotalWithCoupon  paid_total_with_coupon  pump_total - volume_l x coupon, d decimals
 *   pumpTotalBeforeCoupon  pump_total_before_coupon  the way back: the pump total for an amount after the coupon
 *   savings              savings                 discount and rest: pump_total - paid_total in two parts
 *   validatePricing      validate_pricing        input errors, all at once
 *   computePricing       compute_pricing         validate, then derive everything
 *
 * Rounding is half away from zero, once, at the end of each formula. Derived values have
 * exactly the scale they are rounded to (prices 3, totals d); typed values are returned
 * unchanged. The server is authoritative; this is for the preview and offline use.
 */
import {
	type Decimal,
	add,
	compare,
	dec,
	decimalPlaces,
	divRound,
	isPositive,
	mul,
	roundHalfAway,
	sub
} from './decimal.ts';

export const VOLUME_DECIMALS = 3;
export const PRICE_PER_L_DECIMALS = 3;
export const COUPON_DECIMALS = 4;
/** Totals are stored as NUMERIC(12,3). */
export const MAX_CURRENCY_DECIMALS = 3;

// Exclusive upper limits, from the NUMERIC columns of fuel_stops.
const MAX_VOLUME = dec('10000');
const MAX_PRICE_PER_L = dec('1000000');
const MAX_TOTAL = dec('1000000000');
const MAX_COUPON = dec('1000');

export type PricingField =
	| 'volume_l'
	| 'pump_total'
	| 'pump_price_per_l'
	| 'coupon_per_l'
	| 'paid_total'
	| 'currency_decimals'
	| 'fx_rate';

export type PricingErrorCode =
	| 'not_positive'
	| 'not_allowed'
	| 'too_many_decimals'
	| 'too_large'
	| 'coupon_too_large'
	| 'out_of_range'
	| 'fx_rate_required';

export interface PricingError {
	field: PricingField;
	code: PricingErrorCode;
}

/** Which pump price the user typed (price_entry); that one is authoritative. */
export type PriceEntry = { kind: 'total'; value: Decimal } | { kind: 'unit'; value: Decimal };

/** Whether the amount paid is calculated or typed from the receipt (paid_entry). */
export type PaidEntry = { kind: 'calculated' } | { kind: 'typed'; value: Decimal };

export interface PricingInput {
	volumeL: Decimal;
	price: PriceEntry;
	couponPerL: Decimal | null;
	paid: PaidEntry;
	/** Decimals of the stop's currency (0 to 3). */
	currencyDecimals: number;
}

export interface Pricing {
	pumpTotal: Decimal;
	pumpPricePerL: Decimal;
	paidTotal: Decimal;
	/** For display and charts only; not stored. */
	paidPricePerL: Decimal;
}

export type PricingResult = { ok: true; value: Pricing } | { ok: false; errors: PricingError[] };

/** total / volume_l, rounded to 3 decimals. Throws if volume_l is 0. */
export function pricePerL(total: Decimal, volumeL: Decimal): Decimal {
	return divRound(total, volumeL, PRICE_PER_L_DECIMALS);
}

/** volume_l x price_per_l, rounded to the currency's decimals. */
export function totalFromPricePerL(
	volumeL: Decimal,
	pricePerL: Decimal,
	decimals: number
): Decimal {
	return roundHalfAway(mul(volumeL, pricePerL), decimals);
}

/**
 * pump_total - volume_l x coupon_per_l (no coupon: pump_total), rounded once, at the end, to
 * the currency's decimals. May be zero or negative; computePricing refuses that.
 */
export function paidTotalWithCoupon(
	pumpTotal: Decimal,
	volumeL: Decimal,
	couponPerL: Decimal | null,
	decimals: number
): Decimal {
	const discount = couponPerL === null ? dec('0') : mul(volumeL, couponPerL);
	return roundHalfAway(sub(pumpTotal, discount), decimals);
}

/**
 * The pump total that belongs to an amount after the discount, so that paidTotalWithCoupon gives back exactly that amount.
 * Where litres x coupon ends in half a unit, plain rounding would be one unit too high.
 */
export function pumpTotalBeforeCoupon(
	after: Decimal,
	volumeL: Decimal,
	couponPerL: Decimal | null,
	decimals: number
): Decimal {
	if (couponPerL === null) return after;
	const total = roundHalfAway(add(after, mul(volumeL, couponPerL)), decimals);
	const back = paidTotalWithCoupon(total, volumeL, couponPerL, decimals);
	return compare(back, after) === 0 ? total : sub(total, { units: 1n, scale: decimals });
}

/** Why the amount paid differs from the pump total. */
export interface Savings {
	/** What the coupon took off; zero without one. */
	discount: Decimal;
	/** What else was paid less (rounding, a rebate); negative when more was paid. */
	rest: Decimal;
}

/**
 * pump_total = paid_total + discount + rest, exactly: the discount is the pump total minus the amount calculated with the
 * coupon (paidTotalWithCoupon), so it is rounded as that one is. For display only; not stored.
 */
export function savings(
	pumpTotal: Decimal,
	volumeL: Decimal,
	couponPerL: Decimal | null,
	paidTotal: Decimal,
	decimals: number
): Savings {
	const calculated = paidTotalWithCoupon(pumpTotal, volumeL, couponPerL, decimals);
	return {
		discount: roundHalfAway(sub(pumpTotal, calculated), decimals),
		rest: roundHalfAway(sub(calculated, paidTotal), decimals)
	};
}

/** A price of 0: the fuel was free. */
export const isFree = (price: PriceEntry): boolean => price.value.units === 0n;

/** Pushes {field, code} if value is not positive, has too many decimals or reaches limit. */
export function checkValue(
	errors: PricingError[],
	field: PricingField,
	value: Decimal,
	maxDecimals: number,
	limit: Decimal,
	zero = false
): void {
	let code: PricingErrorCode;
	if (!isPositive(value) && !(zero && value.units === 0n)) code = 'not_positive';
	else if (decimalPlaces(value) > maxDecimals) code = 'too_many_decimals';
	else if (compare(value, limit) >= 0) code = 'too_large';
	else return;
	errors.push({ field, code });
}

/**
 * Checks the typed values: positive, not too many decimals, within the column limits. A price of 0 is free fuel, which has
 * no coupon and no typed amount paid but 0 (not_allowed); an amount paid of 0 with a price is a voucher for all of it.
 * Returns every problem, at most one per field, in input order; empty means valid.
 */
export function validatePricing(input: PricingInput): PricingError[] {
	const errors: PricingError[] = [];
	const d = input.currencyDecimals;
	if (!Number.isInteger(d) || d < 0 || d > MAX_CURRENCY_DECIMALS) {
		return [{ field: 'currency_decimals', code: 'out_of_range' }];
	}
	checkValue(errors, 'volume_l', input.volumeL, VOLUME_DECIMALS, MAX_VOLUME);
	if (input.price.kind === 'total') {
		checkValue(errors, 'pump_total', input.price.value, d, MAX_TOTAL, true);
	} else {
		checkValue(
			errors,
			'pump_price_per_l',
			input.price.value,
			PRICE_PER_L_DECIMALS,
			MAX_PRICE_PER_L,
			true
		);
	}
	const free = isFree(input.price);
	if (free && input.couponPerL !== null) {
		errors.push({ field: 'coupon_per_l', code: 'not_allowed' });
	} else if (input.couponPerL !== null) {
		checkValue(errors, 'coupon_per_l', input.couponPerL, COUPON_DECIMALS, MAX_COUPON);
	}
	if (free && input.paid.kind === 'typed' && input.paid.value.units !== 0n) {
		errors.push({ field: 'paid_total', code: 'not_allowed' });
	} else if (input.paid.kind === 'typed') {
		checkValue(errors, 'paid_total', input.paid.value, d, MAX_TOTAL, true);
	}
	return errors;
}

/**
 * Validates the input, then derives the missing pump value, the amount paid and the paid price
 * per litre. Errors on derived values: pump_total / pump_price_per_l that round to zero
 * (not_positive) or exceed their column (too_large), coupon_too_large. A typed amount paid may be
 * above the pump total (rounding up, a card fee).
 */
export function computePricing(input: PricingInput): PricingResult {
	const inputErrors = validatePricing(input);
	if (inputErrors.length > 0) return { ok: false, errors: inputErrors };
	const volume = input.volumeL;
	const d = input.currencyDecimals;

	const [pumpTotal, pumpPricePerL] =
		input.price.kind === 'total'
			? [input.price.value, pricePerL(input.price.value, volume)]
			: [totalFromPricePerL(volume, input.price.value, d), input.price.value];

	if (isFree(input.price)) {
		const nothing = { units: 0n, scale: d };
		const perL = { units: 0n, scale: PRICE_PER_L_DECIMALS };
		return {
			ok: true,
			value: { pumpTotal, pumpPricePerL, paidTotal: nothing, paidPricePerL: perL }
		};
	}

	const errors: PricingError[] = [];
	if (!isPositive(pumpTotal)) errors.push({ field: 'pump_total', code: 'not_positive' });
	else if (compare(pumpTotal, MAX_TOTAL) >= 0)
		errors.push({ field: 'pump_total', code: 'too_large' });
	if (!isPositive(pumpPricePerL)) errors.push({ field: 'pump_price_per_l', code: 'not_positive' });
	else if (compare(pumpPricePerL, MAX_PRICE_PER_L) >= 0) {
		errors.push({ field: 'pump_price_per_l', code: 'too_large' });
	}
	if (errors.length > 0) return { ok: false, errors };

	let paidTotal: Decimal;
	if (input.paid.kind === 'calculated') {
		paidTotal = paidTotalWithCoupon(pumpTotal, volume, input.couponPerL, d);
		if (!isPositive(paidTotal)) {
			return { ok: false, errors: [{ field: 'coupon_per_l', code: 'coupon_too_large' }] };
		}
	} else {
		paidTotal = input.paid.value;
	}

	return {
		ok: true,
		value: { pumpTotal, pumpPricePerL, paidTotal, paidPricePerL: pricePerL(paidTotal, volume) }
	};
}
