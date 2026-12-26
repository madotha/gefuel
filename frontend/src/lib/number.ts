import { getLocale } from './paraglide/runtime.js';

/**
 * The language of the texts with the browser's region: German in Switzerland and in Germany write numbers and dates
 * differently.
 */
export function regionLocale(
	language: string = getLocale(),
	browser: readonly string[] = navigator.languages
): string {
	return browser.find((tag) => tag === language || tag.startsWith(`${language}-`)) ?? language;
}

/** Spaces of all kinds and apostrophes only group digits. */
const GROUPING = /[\s'’]/g;

/**
 * A typed number as the decimal string the API takes ("1'234,5" is "1234.5"), or null when it is none. Comma and
 * point both work as decimal separator. The numbers here have at most two decimals, so one separator before exactly
 * three digits groups thousands ("12.345" km), like one that occurs several times or before the other one.
 */
export function decimalText(typed: string): string | null {
	const text = typed.replace(GROUPING, '');
	if (!/^\d[\d.,]*$/.test(text)) return null;
	const at = Math.max(text.lastIndexOf(','), text.lastIndexOf('.'));
	if (at === -1) return text;
	const separator = text[at];
	const other = separator === ',' ? '.' : ',';
	const whole = text.slice(0, at);
	const fraction = text.slice(at + 1);
	const thousands = (part: string, by: string) =>
		new RegExp(`^[1-9]\\d{0,2}(\\${by}\\d{3})+$`).test(part);
	if (!whole.includes(other) && thousands(text, separator)) return text.replaceAll(separator, '');
	if (fraction === '') return null;
	if (/^\d+$/.test(whole)) return `${whole}.${fraction}`;
	return thousands(whole, other) ? `${whole.replaceAll(other, '')}.${fraction}` : null;
}

/** A decimal string of the API ("55.5") for the screen. Intl reads the string itself: no rounding on the way. */
export function formatNumber(value: string, locale: string = regionLocale()): string {
	return new Intl.NumberFormat(locale, { maximumFractionDigits: 20 }).format(value as `${number}`);
}

/** With exactly `digits` decimals, rounded half away from zero ("6.80" with 1: "6.8"). */
export function formatFixed(
	value: string,
	digits: number = decimalsOf(value),
	locale: string = regionLocale()
): string {
	return new Intl.NumberFormat(locale, {
		minimumFractionDigits: digits,
		maximumFractionDigits: digits
	}).format(value as `${number}`);
}

/** The decimals a decimal string is written with; the server writes money with its currency's. */
export const decimalsOf = (value: string): number => (value.split('.')[1] ?? '').length;

/** The same for an input: no grouping, so it can be edited easily. */
export function editableNumber(value: string, locale: string = regionLocale()): string {
	return new Intl.NumberFormat(locale, { maximumFractionDigits: 20, useGrouping: false }).format(
		value as `${number}`
	);
}

/** An ISO date (`YYYY-MM-DD`) for the screen. */
export function formatDate(value: string, locale: string = regionLocale()): string {
	return new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeZone: 'UTC' }).format(
		new Date(`${value}T00:00:00Z`)
	);
}

/**
 * A typed amount, price or volume as the decimal string the API takes, or null when it is none. Unlike `decimalText` a
 * single comma or point always is the decimal separator, whatever follows: a price of "1.859" and "42.200" litres have
 * three decimals. Only a separator that occurs several times, or before the other one, groups digits.
 */
export function amountText(typed: string): string | null {
	const text = typed.replace(GROUPING, '');
	// "42." is 42, so the calculated values do not flicker while someone types.
	const single = /^(\d*)(?:[.,](\d*))?$/.exec(text);
	if (single && /\d/.test(text)) return (single[1] || '0') + (single[2] ? `.${single[2]}` : '');
	return decimalText(text);
}

/** A text while it is typed: no decimal too many, or (`grouped`) digits that can still become a group of thousands. */
export function fitsDecimals(text: string, decimals: number, grouped = false): boolean {
	if ((/[.,](\d*)$/.exec(text)?.[1] ?? '').length <= decimals) return true;
	return grouped && /^[1-9]\d{0,2}([.,])(\d{3}\1)*\d{1,3}$/.test(text.replace(GROUPING, ''));
}

/** A decimal string for the screen with exactly this many decimals ("78.40" stays "78.40"). */
export function formatDecimals(
	value: string,
	decimals: number,
	locale: string = regionLocale()
): string {
	return new Intl.NumberFormat(locale, {
		minimumFractionDigits: decimals,
		maximumFractionDigits: decimals
	}).format(value as `${number}`);
}

/** An instant of the API with its offset, as the clock on the wall showed it there: "12 Dec 2026, 17:42". */
export function formatWallTime(value: string, locale: string = regionLocale()): string {
	return new Intl.DateTimeFormat(locale, {
		dateStyle: 'medium',
		timeStyle: 'short',
		timeZone: 'UTC'
	}).format(new Date(`${value.slice(0, 16)}:00Z`));
}
