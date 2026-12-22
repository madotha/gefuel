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
