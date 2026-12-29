import type { StatPeriod, StatVerdict } from '#lib/api/client.ts';
import { compare, dec, formatDecimal, roundHalfAway, sub } from '#lib/calc/index.ts';
import { formatFixed } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { beganInside, comparedText } from './period.ts';

/** What the page of a statistic shows, as texts: each statistic makes them from its answer, StatPage.svelte lays them out. */
export interface StatView {
	/** The number of the page. Null: there is none, and `missing` says what it needs. */
	number: {
		/** What it is, e.g. "On average". */
		label: string;
		value: string;
		unit: string;
		/** What it is made of. */
		base: string;
	} | null;
	missing: string;
	compared: Compared | null;
	/** Three to five. */
	facts: Fact[];
	/** Whole sentences: how to read the page, and what does not count. */
	notes: string[];
	/** The numbers of the chart. Null: there is none. */
	table: StatTable | null;
	/** What stands in the place of the chart is a list that can be read as it is, so there is no table of it. */
	list?: boolean;
	/** The statistic says nothing about this vehicle, in whichever period: only these words are shown, and nothing is offered. */
	notOffered?: { title: string; text: string };
}

/** So many rows of a list or a table are shown at first. */
export const FIRST_ROWS = 12;
/** One that is a little longer is shown whole: a button for two rows is no help. */
export const isLong = (count: number): boolean => count > FIRST_ROWS + 3;

export interface Compared {
	/** The span compared with. */
	label: string;
	value: string;
	/** Only where the difference is more than chance. */
	words?: string;
}

export interface Fact {
	label: string;
	value: string;
	/** Smaller, behind it. */
	more?: string;
}

export interface StatTable {
	/** Its name, for screen readers. */
	caption: string;
	/** How much is in it. */
	hint: string;
	/** The first one names the rows. */
	columns: string[];
	rows: { key: string; cells: string[] }[];
}

type Values = {
	now: string | null | undefined;
	before: string | null | undefined;
	/** The decimals that are shown. */
	digits: number;
	unit?: string;
};

const shown = (value: string, { digits, unit }: Values) =>
	[formatFixed(value, digits), unit].filter(Boolean).join(' ');

/**
 * A mean or a rate beside that of the span before. Words only by the server's verdict; with too little data both numbers stand
 * there and nothing else. The difference is that of the numbers as shown, so the reader's sum comes out right.
 */
export function compareRate(
	period: StatPeriod,
	verdict: StatVerdict | null | undefined,
	values: Values
): Compared | null {
	const { now, before, digits } = values;
	if (now == null || before == null) return null;
	const [a, b] = [now, before].map((value) => roundHalfAway(dec(value), digits));
	const difference = compare(a, b) > 0 ? sub(a, b) : sub(b, a);
	const amount =
		compare(difference, dec('0')) === 0 ? null : formatFixed(formatDecimal(difference), digits);
	const words =
		verdict === 'less'
			? amount
				? m.stat_less({ amount })
				: m.stat_little_less()
			: verdict === 'more'
				? amount
					? m.stat_more({ amount })
					: m.stat_little_more()
				: verdict === 'same'
					? m.stat_same()
					: undefined;
	return { label: comparedText(period), value: shown(before, values), words };
}

/** A sum (money, stops, litres) beside that of the span before: never in words, and not at all when logging began inside that span. */
export function compareSum(period: StatPeriod, values: Values): Compared | null {
	if (values.now == null || values.before == null || beganInside(period)) return null;
	return { label: comparedText(period), value: shown(values.before, values) };
}

/** Sentences of a page: whatever is false, empty or missing is left out. */
export const said = (list: (string | false | null | undefined)[]): string[] =>
	list.filter((text): text is string => !!text);
