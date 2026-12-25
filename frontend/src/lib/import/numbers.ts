import { compare, dec, parseDecimal, roundHalfAway, sub, type Decimal } from '#lib/calc/index.ts';
import { amountText, decimalText } from '#lib/number.ts';

/** What separates the decimals in the texts of a sheet; null: nothing there says it. */
export type Separator = ',' | '.' | null;

const GROUPING = /[\s'’]/g;
/** Units and currencies around a number. A mile or a gallon is none of them. */
const BEFORE = /^(?:chf|eur|usd|gbp|s?fr\.?|€|\$|£)\s*/i;
const AFTER =
	/\s*(?:(?:chf|eur|usd|gbp|s?fr\.?|€|\$|£)?\s*(?:\/|pro|per)\s*(?:l|lt|ltr|liter|litre)|chf|eur|usd|gbp|s?fr\.?|€|\$|£|l|lt|ltr|liters?|litres?|km)$/i;

/** The bare number of a text, without a sign; null when there is something else in it. */
function bare(text: string): { digits: string; negative: boolean } | null {
	const digits = text
		.trim()
		.replace(BEFORE, '')
		.replace(AFTER, '')
		// "78.–" is a full amount.
		.replace(/[.,][-–—]+$/, '')
		.replace(GROUPING, '');
	const match = /^([-+−]?)(\d[\d.,]*|[.,]\d+)$/.exec(digits);
	return match && { digits: match[2], negative: match[1] === '-' || match[1] === '−' };
}

/** Which separator this text uses for sure. "12.345" says nothing: it may be 12345 km or 12.345 litres. */
function evidence(digits: string): Separator {
	const at = Math.max(digits.lastIndexOf(','), digits.lastIndexOf('.'));
	if (at === -1) return null;
	const last = digits[at] as ',' | '.';
	const other = last === ',' ? '.' : ',';
	const whole = digits.slice(0, at);
	if (whole.includes(other)) return last;
	if (whole.includes(last)) return /^\d{1,3}(?:[.,]\d{3})+$/.test(digits) ? other : null;
	return digits.length - at - 1 !== 3 || !/^[1-9]\d{0,2}$/.test(whole) ? last : null;
}

/** The separator the texts agree on; `mixed` when they do not. */
export function separatorOf(texts: Iterable<string>): Separator | 'mixed' {
	let found: Separator = null;
	for (const text of texts) {
		const number = bare(text);
		const said = number && evidence(number.digits);
		if (said && found && said !== found) return 'mixed';
		found ??= said;
	}
	return found;
}

/**
 * A text as a decimal string, or null when it is no number. `distance`: without any hint "12.345" is 12345 for
 * kilometres and 12.345 for everything else, as in the form. In a mixed column such a text stays unread.
 */
export function numberText(
	text: string,
	separator: Separator | 'mixed',
	distance: boolean
): string | null {
	const number = bare(text);
	if (number === null) return null;
	const { digits, negative } = number;
	const own = evidence(digits);
	if (separator === 'mixed' && own === null && /[.,]/.test(digits)) return null;
	const point = separator === 'mixed' ? own : separator;
	let value: string | null;
	if (point === null) value = distance ? decimalText(digits) : amountText(digits);
	else {
		const group = point === ',' ? '\\.' : ',';
		const shape = new RegExp(`^(?:\\d*|\\d{1,3}(?:${group}\\d{3})+)(?:\\${point}\\d*)?$`);
		value = shape.test(digits)
			? digits.replace(new RegExp(group, 'g'), '').replace(point, '.').replace(/\.$/, '')
			: null;
		if (value?.startsWith('.')) value = `0${value}`;
	}
	return value && negative ? `-${value}` : value;
}

const NOISE = dec('0.000001');

export interface Fitted {
	value: Decimal;
	/** The number had more decimals than the field takes, and they meant something. */
	rounded: boolean;
}

/** A number as the field holds it. What floating point adds behind the sixth decimal is nothing anybody typed. */
export function fit(text: string, decimals: number): Fitted | null {
	const exact = parseDecimal(text);
	if (exact === null) return null;
	const value = exact.scale > decimals ? roundHalfAway(exact, decimals) : exact;
	const off = sub(exact, value);
	const size = off.units < 0n ? { ...off, units: -off.units } : off;
	return { value, rounded: compare(size, NOISE) >= 0 };
}
