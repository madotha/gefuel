/** Day or month first in "3/4/2026". */
export type DateOrder = 'dmy' | 'mdy';

export interface ReadDate {
	/** `YYYY-MM-DD` */
	date: string;
	/** `HH:mm:ss`; null: the file has none. */
	time: string | null;
	/** An instant with its offset, as Gefuel writes it. */
	exact: string | null;
}

interface Parts {
	year: number;
	/** The numbers beside the year as written. `fixed`: month and day are known. */
	first: number;
	second: number;
	separator: '.' | '/' | '-' | 'fixed';
	time: string | null;
	exact: string | null;
}

const MONTHS = [
	['januar', 'jänner', 'january', 'jan'],
	['februar', 'february', 'feb'],
	['märz', 'maerz', 'march', 'mär', 'mrz', 'mar'],
	['april', 'apr'],
	['mai', 'may'],
	['juni', 'june', 'jun'],
	['juli', 'july', 'jul'],
	['august', 'aug'],
	['september', 'sept', 'sep'],
	['oktober', 'october', 'okt', 'oct'],
	['november', 'nov'],
	['dezember', 'december', 'dez', 'dec']
];
const monthOf = (name: string): number =>
	MONTHS.findIndex((names) => names.includes(name.toLowerCase())) + 1;

const WEEKDAY =
	/^(?:mo|di|mi|do|fr|sa|so|montag|dienstag|mittwoch|donnerstag|freitag|samstag|sonnabend|sonntag|mon|tue|tues|wed|thu|thur|thurs|fri|sat|sun|monday|tuesday|wednesday|thursday|friday|saturday|sunday)(?:\.,?|,|(?=\s))\s*/i;
const TIME = String.raw`(?:(?:,|T|\s)\s*(\d{1,2})[:.](\d{2})(?:[:.](\d{2})(?:\.\d+)?)?\s*(am|pm|uhr)?)?`;
const ISO = new RegExp(
	String.raw`^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})${TIME}(Z|[+-]\d{2}:\d{2})?$`,
	'i'
);
const NUMERIC = new RegExp(
	String.raw`^(\d{1,2})\s?([./-])\s?(\d{1,2})\s?\2\s?(\d{4}|\d{2})${TIME}$`,
	'i'
);
const DAY_NAME = new RegExp(
	String.raw`^(\d{1,2})(?:\.|st|nd|rd|th)?[\s-]*(\p{L}{3,9})\.?,?[\s-]*(\d{4}|\d{2})${TIME}$`,
	'iu'
);
const NAME_DAY = new RegExp(
	String.raw`^(\p{L}{3,9})\.?\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})${TIME}$`,
	'iu'
);

const two = (value: number | string) => String(value).padStart(2, '0');

function clock(hours?: string, minutes?: string, seconds?: string, half?: string): string | null {
	if (hours === undefined || minutes === undefined) return null;
	let hour = Number(hours);
	const mark = half?.toLowerCase();
	if (mark === 'pm' && hour < 12) hour += 12;
	if (mark === 'am' && hour === 12) hour = 0;
	const at = `${two(hour)}:${minutes}:${seconds ?? '00'}`;
	return hour < 24 && Number(minutes) < 60 && Number(seconds ?? 0) < 60 ? at : 'wrong';
}

const fullYear = (text: string): number =>
	text.length === 4 ? Number(text) : Number(text) + (Number(text) < 70 ? 2000 : 1900);

/** A text that has the form of a date; whether it is a day of the calendar is another question. */
export function dateParts(typed: string): Parts | null {
	const text = typed.trim().replace(WEEKDAY, '');
	let match = ISO.exec(text);
	if (match) {
		const [, year, month, day, h, min, s, half, offset] = match;
		return {
			year: Number(year),
			first: Number(day),
			second: Number(month),
			separator: 'fixed',
			time: clock(h, min, s, half),
			exact: offset && h ? text : null
		};
	}
	match = NUMERIC.exec(text);
	if (match) {
		const [, first, separator, second, year, h, min, s, half] = match;
		return {
			year: fullYear(year),
			first: Number(first),
			second: Number(second),
			separator: separator as Parts['separator'],
			time: clock(h, min, s, half),
			exact: null
		};
	}
	match = DAY_NAME.exec(text);
	const named = match ? null : NAME_DAY.exec(text);
	const [day, name, year, ...time] = match
		? match.slice(1)
		: named
			? [named[2], named[1], ...named.slice(3)]
			: [];
	if (!day || monthOf(name) === 0) return null;
	return {
		year: fullYear(year),
		first: Number(day),
		second: monthOf(name),
		separator: 'fixed',
		time: clock(...(time as string[])),
		exact: null
	};
}

/**
 * The order the dates of a column are written in: decided by a number above 12. `ask`: nothing says it, and it makes a
 * difference. `mixed`: both occur, so some of them cannot be read. Points stand for day first unless a number is against it.
 */
export function dateOrderOf(texts: Iterable<string>): DateOrder | 'ask' | 'mixed' {
	let [dayFirst, monthFirst, open] = [false, false, false];
	for (const text of texts) {
		const parts = dateParts(text);
		if (!parts || parts.separator === 'fixed') continue;
		if (parts.first > 12) dayFirst = true;
		else if (parts.second > 12) monthFirst = true;
		else if (parts.first !== parts.second && parts.separator !== '.') open = true;
	}
	if (dayFirst && monthFirst) return 'mixed';
	if (monthFirst) return 'mdy';
	return dayFirst || !open ? 'dmy' : 'ask';
}

/** The day of a text; null when it is none. */
export function readDate(text: string, order: DateOrder): ReadDate | null {
	const parts = dateParts(text);
	if (!parts || parts.time === 'wrong') return null;
	const swapped = order === 'mdy' && parts.separator !== 'fixed';
	const [day, month] = swapped ? [parts.second, parts.first] : [parts.first, parts.second];
	const at = new Date(Date.UTC(parts.year, month - 1, day));
	if (at.getUTCMonth() !== month - 1 || at.getUTCDate() !== day) return null;
	return {
		date: `${String(parts.year).padStart(4, '0')}-${two(month)}-${two(day)}`,
		time: parts.time,
		exact: parts.exact
	};
}

/** Somebody meant one day here: a wrong one ("31.02.2026") must be asked about, "Season 2026" or a span not. */
export function looksLikeDate(text: string): boolean {
	const found = text.match(/\d{1,4}\s?[./-]\s?\d{1,2}\s?[./-]\s?\d{0,4}/g) ?? [];
	return dateParts(text) !== null || (found.length === 1 && text.length - found[0].length <= 12);
}
