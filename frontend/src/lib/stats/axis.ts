import type { StatPeriod } from '#lib/api/client.ts';
import { decimalsOf, formatFixed, regionLocale } from '#lib/number.ts';

/** The edges, lines and names of a chart. Drawing only: plain numbers. */

/** Below this share of its middle value the height of a chart is not less: small differences must not look like large ones. */
const LEAST_SHARE = 0.2;

/** Round values from the bottom to the top edge, 3 to 5 of them, with all `values` between them. */
export function heights(values: number[]): number[] {
	const [low, high] = [Math.min(...values), Math.max(...values)];
	const least = Math.max((Math.abs(low + high) / 2) * LEAST_SHARE, 0.001);
	const power = 10 ** Math.floor(Math.log10(Math.max(high - low, least)));
	// The last one always fits.
	for (const step of [0.2, 0.5, 1, 2, 5, 10].map((part) => part * power)) {
		// 0.1 and its multiples are not exact: a value on a line belongs to it.
		let first = Math.floor(low / step + 1e-9);
		let last = Math.ceil(high / step - 1e-9);
		while (last - first < 2 || (last - first) * step < least - 1e-9) {
			if (first > 0 && high - (last - 1) * step < low - first * step) last += 1;
			else if (first > 0) first -= 1;
			else last += 1;
		}
		if (last - first <= 4)
			return Array.from({ length: last - first + 1 }, (_, index) =>
				Number(((first + index) * step).toPrecision(12))
			);
	}
	return [low, high];
}

export const dayNumber = (date: string): number => Date.parse(`${date}T00:00:00Z`) / 86_400_000;

/** From 0 to 1: where a date lies between two others. A single day lies in the middle. */
export function placeOf(date: string, from: string, to: string): number {
	const [at, first, last] = [date, from, to].map(dayNumber);
	return last === first ? 0.5 : Math.min(1, Math.max(0, (at - first) / (last - first)));
}

export interface Tick {
	place: number;
	label: string;
}

const text = (date: string, options: Intl.DateTimeFormatOptions) =>
	new Intl.DateTimeFormat(regionLocale(), { ...options, timeZone: 'UTC' }).format(
		new Date(`${date}T00:00:00Z`)
	);

/** Names below a span of dates, at most `most`: months where they begin; for a few weeks its first and last day. */
export function monthTicks(from: string, to: string, most: number): Tick[] {
	const starts: string[] = [];
	const [year, month] = from.split('-').map(Number);
	for (let index = month - 1; ; index += 1) {
		const start = `${year + Math.floor(index / 12)}-${String((index % 12) + 1).padStart(2, '0')}-01`;
		if (start > to) break;
		if (start >= from) starts.push(start);
	}
	if (starts.length < 2) {
		const day = { day: 'numeric', month: 'short' } as const;
		return (from === to ? [from] : [from, to]).map((date) => ({
			place: placeOf(date, from, to),
			label: text(date, day)
		}));
	}
	const step = [1, 2, 3, 4, 6, 12].find((each) => starts.length / each <= most) ?? 12;
	const crosses = from.slice(0, 4) !== to.slice(0, 4);
	return starts
		.filter((start) => starts.length <= most || (Number(start.slice(5, 7)) - 1) % step === 0)
		.map((start) => ({
			place: placeOf(start, from, to),
			// Where a year begins its number stands: two Octobers are told apart.
			label:
				crosses && start.slice(5, 7) === '01' ? start.slice(0, 4) : text(start, { month: 'short' })
		}));
}

/** Of names side by side at most `most`, always with the last one. */
export function thinned<T>(all: T[], most: number): T[] {
	const step = Math.max(1, Math.ceil(all.length / most));
	return all.filter((_, index) => (all.length - 1 - index) % step === 0);
}

/** Round values with their names, all with the decimals of the finest one. */
export function named(values: number[]): { value: number; label: string }[] {
	const marks = heights(values);
	const digits = Math.max(...marks.map((mark) => decimalsOf(String(mark))));
	return marks.map((value) => ({ value, label: formatFixed(String(value), digits) }));
}

/**
 * The dates a chart over time spans: from the first stop on (the period may begin before it), to today, or to the end of a period that is
 * over, or to the newest entry where that is dated later. No further: an empty half would only press the points together.
 */
export function frameOf(
	{ span, stops, today }: Pick<StatPeriod, 'span' | 'stops' | 'today'>,
	newest: string
): { from: string; to: string } {
	const from = [span?.from, stops?.from].reduce<string>(
		(first, date) => (date && date > first ? date : first),
		''
	);
	const last = span && span.to < today ? span.to : today;
	return { from, to: last > newest ? last : newest };
}
