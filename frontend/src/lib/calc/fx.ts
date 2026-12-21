/**
 * Exchange rate and conversion of a stop's amount paid into its car's currency
 * (concept/architecture.md, section 5, "Currency").
 *
 * Mirrors `backend/crates/calc/src/fx.rs` one to one:
 *
 *   crossRate     cross_rate      eur_rate(car) / eur_rate(stop), 8 decimals
 *   convertToCar  convert_to_car  paid_total x fx_rate, the car currency's decimals
 *   ecbRate       ecb_rate        rate from a list of ECB rates for a stop's local date
 *   resolveFx     resolve_fx      same currency, typed (manual) or ECB rate; else required
 *
 * fx_rate is the number of units of the car's currency for 1 unit of the stop's currency.
 * Dates are ISO strings (YYYY-MM-DD). Rounding is half away from zero, as everywhere.
 */
import { type Decimal, dec, divRound, isPositive, mul, roundHalfAway } from './decimal.ts';
import { type PricingError, checkValue } from './pricing.ts';

export const FX_RATE_DECIMALS = 8;
export const MAX_RATE_AGE_DAYS = 7;
export const EUR = 'EUR';

/** NUMERIC(18,8). */
const MAX_FX_RATE = dec('10000000000');
const ONE = dec('1');

export type FxSource = 'same' | 'ecb' | 'manual';

/** One published ECB rate (a row of exchange_rates): units of currency per 1 EUR. */
export interface EurRate {
	rateDate: string;
	currency: string;
	eurRate: Decimal;
}

/** The rate fixed for a stop (fx_rate, fx_source, fx_rate_date). */
export interface Fx {
	rate: Decimal;
	source: FxSource;
	/** The ECB publication date used; null for same and manual. */
	rateDate: string | null;
}

export type FxResult = { ok: true; value: Fx } | { ok: false; error: PricingError };

/** carEurRate / stopEurRate, rounded to 8 decimals. Throws if stopEurRate is 0. */
export function crossRate(stopEurRate: Decimal, carEurRate: Decimal): Decimal {
	return divRound(carEurRate, stopEurRate, FX_RATE_DECIMALS);
}

/** paid_total x fx_rate, rounded to the car currency's decimals: paid_total_car. */
export function convertToCar(paidTotal: Decimal, fxRate: Decimal, carDecimals: number): Decimal {
	return roundHalfAway(mul(paidTotal, fxRate), carDecimals);
}

/** Days from a to b (ISO dates); integer arithmetic on UTC midnights. */
function daysBetween(a: string, b: string): number {
	const day = (text: string): number => {
		const [y, m, d] = text.split('-').map(Number);
		return Date.UTC(y, m - 1, d) / 86_400_000;
	};
	return day(b) - day(a);
}

function eurRateOn(rates: EurRate[], currency: string, date: string): Decimal | null {
	if (currency === EUR) return ONE;
	const found = rates.find(
		(r) => r.rateDate === date && r.currency === currency && isPositive(r.eurRate)
	);
	return found ? found.eurRate : null;
}

/**
 * The ECB cross rate for a stop on localDate: from the newest publication date with
 * rate_date <= localDate, at most 7 days back, on which both currencies have a rate (both
 * rates always come from the same date). Null: the rate must be typed.
 */
export function ecbRate(
	rates: EurRate[],
	stopCurrency: string,
	carCurrency: string,
	localDate: string
): Fx | null {
	const dates = [...new Set(rates.map((r) => r.rateDate))]
		.filter((d) => {
			const age = daysBetween(d, localDate);
			return age >= 0 && age <= MAX_RATE_AGE_DAYS;
		})
		.sort()
		.reverse();
	for (const date of dates) {
		const stop = eurRateOn(rates, stopCurrency, date);
		const car = eurRateOn(rates, carCurrency, date);
		if (stop !== null && car !== null) {
			return { rate: crossRate(stop, car), source: 'ecb', rateDate: date };
		}
	}
	return null;
}

/** Checks a typed rate: positive, at most 8 decimals, below NUMERIC(18,8)'s limit. */
export function validateFxRate(rate: Decimal): PricingError | null {
	const errors: PricingError[] = [];
	checkValue(errors, 'fx_rate', rate, FX_RATE_DECIMALS, MAX_FX_RATE);
	return errors[0] ?? null;
}

/**
 * The rate for a stop, in this order: the same currency gives 1 (same, a typed rate is
 * ignored); a typed rate is used as typed (manual); else the ECB rate of ecbRate. Errors as
 * {field: fx_rate, code}: an invalid typed rate, or no rate found (fx_rate_required).
 */
export function resolveFx(
	stopCurrency: string,
	carCurrency: string,
	localDate: string,
	typedRate: Decimal | null,
	rates: EurRate[]
): FxResult {
	if (stopCurrency === carCurrency) {
		return { ok: true, value: { rate: ONE, source: 'same', rateDate: null } };
	}
	if (typedRate !== null) {
		const error = validateFxRate(typedRate);
		if (error) return { ok: false, error };
		return { ok: true, value: { rate: typedRate, source: 'manual', rateDate: null } };
	}
	const fx = ecbRate(rates, stopCurrency, carCurrency, localDate);
	return fx
		? { ok: true, value: fx }
		: { ok: false, error: { field: 'fx_rate', code: 'fx_rate_required' } };
}
