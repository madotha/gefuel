import { compare, dec, formatDecimal, sub, type Decimal } from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { regionLocale } from '#lib/number.ts';

/** What was paid against the effective price (litres x price minus discount). */
export interface Rounding {
	/** Paid minus effective price, with its sign, for the screen. */
	amount: string;
	/** More was paid. */
	more: boolean;
	/** So little that it is the till's rounding; else it is a difference that has another reason. */
	small: boolean;
}

const size = (value: Decimal): Decimal =>
	value.units < 0n ? { ...value, units: -value.units } : value;

/**
 * Null when both are the same. Cash is rounded by some cents: below 1 unit of the currency it counts as rounding, below 10
 * where there are no smaller coins (yen).
 */
export function roundingOf(
	paid: string,
	effective: string,
	currency: string,
	locale: string = regionLocale()
): Rounding | null {
	const decimals = currencyDecimals(currency);
	const difference = sub(dec(paid), dec(effective));
	if (difference.units === 0n) return null;
	return {
		amount: new Intl.NumberFormat(locale, {
			minimumFractionDigits: decimals,
			maximumFractionDigits: decimals,
			signDisplay: 'always'
		}).format(formatDecimal(difference) as `${number}`),
		more: difference.units > 0n,
		small: compare(size(difference), dec(decimals === 0 ? '10' : '1')) < 0
	};
}
