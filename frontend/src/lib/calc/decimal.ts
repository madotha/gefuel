/**
 * Exact decimal numbers on BigInt: value = units / 10^scale. Money, litres and rates never
 * pass through a JavaScript number. The Rust side uses `rust_decimal`; both print the same
 * strings (the scale is kept, so "1.850" stays "1.850").
 */
export interface Decimal {
	readonly units: bigint;
	readonly scale: number;
}

const DECIMAL_PATTERN = /^(-?)(\d+)(?:\.(\d+))?$/;

const pow10 = (n: number): bigint => 10n ** BigInt(n);

/** Parses a plain decimal string ("-12.340"); anything else (exponents, commas, spaces) is null. */
export function parseDecimal(text: string): Decimal | null {
	const match = DECIMAL_PATTERN.exec(text);
	if (!match) return null;
	const [, sign, whole, fraction = ''] = match;
	const units = BigInt(whole + fraction);
	return { units: sign === '-' ? -units : units, scale: fraction.length };
}

/** Like parseDecimal, but throws on invalid input (for constants and trusted data). */
export function dec(text: string): Decimal {
	const value = parseDecimal(text);
	if (value === null) throw new RangeError(`not a decimal: ${text}`);
	return value;
}

/** The value as a plain string with exactly `scale` decimals, without a "-" for zero. */
export function formatDecimal(value: Decimal): string {
	const negative = value.units < 0n;
	const digits = (negative ? -value.units : value.units).toString();
	const sign = negative ? '-' : '';
	if (value.scale === 0) return sign + digits;
	const padded = digits.padStart(value.scale + 1, '0');
	return `${sign}${padded.slice(0, -value.scale)}.${padded.slice(-value.scale)}`;
}

/** Decimals as written, without trailing zeros ("1.850" has 2). */
export function decimalPlaces(value: Decimal): number {
	let { units, scale } = value;
	while (scale > 0 && units % 10n === 0n) {
		units /= 10n;
		scale -= 1;
	}
	return scale;
}

function align(a: Decimal, b: Decimal): [bigint, bigint, number] {
	const scale = Math.max(a.scale, b.scale);
	return [a.units * pow10(scale - a.scale), b.units * pow10(scale - b.scale), scale];
}

/** -1, 0 or 1. */
export function compare(a: Decimal, b: Decimal): number {
	const [x, y] = align(a, b);
	return x < y ? -1 : x > y ? 1 : 0;
}

export const isPositive = (value: Decimal): boolean => value.units > 0n;

export function add(a: Decimal, b: Decimal): Decimal {
	const [x, y, scale] = align(a, b);
	return { units: x + y, scale };
}

export function sub(a: Decimal, b: Decimal): Decimal {
	const [x, y, scale] = align(a, b);
	return { units: x - y, scale };
}

export function mul(a: Decimal, b: Decimal): Decimal {
	return { units: a.units * b.units, scale: a.scale + b.scale };
}

/** numerator / denominator rounded half away from zero to an integer. */
function divideRounded(numerator: bigint, denominator: bigint): bigint {
	if (denominator === 0n) throw new RangeError('division by zero');
	const negative = numerator < 0n !== denominator < 0n;
	const n = numerator < 0n ? -numerator : numerator;
	const d = denominator < 0n ? -denominator : denominator;
	let quotient = n / d;
	if (2n * (n % d) >= d) quotient += 1n;
	return negative ? -quotient : quotient;
}

/** Rounds half away from zero to exactly `dp` decimals (the scale is `dp` afterwards). */
export function roundHalfAway(value: Decimal, dp: number): Decimal {
	if (value.scale <= dp) return { units: value.units * pow10(dp - value.scale), scale: dp };
	return { units: divideRounded(value.units, pow10(value.scale - dp)), scale: dp };
}

/** The exact quotient a / b, rounded half away from zero to `dp` decimals. Throws if b is 0. */
export function divRound(a: Decimal, b: Decimal, dp: number): Decimal {
	// a/b = (a.units / b.units) * 10^(b.scale - a.scale); shifted by 10^dp to get integer units.
	const shift = b.scale - a.scale + dp;
	const numerator = shift >= 0 ? a.units * pow10(shift) : a.units;
	const denominator = shift >= 0 ? b.units : b.units * pow10(-shift);
	return { units: divideRounded(numerator, denominator), scale: dp };
}
