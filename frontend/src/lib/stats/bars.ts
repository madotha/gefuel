import type { StatBucket, StatPeriod } from '#lib/api/client.ts';
import { regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Bar } from '#lib/ui/MonthBars.svelte';
import { dayText } from './period.ts';

/** The quarters, months or years of a statistic as bars and as table rows: the same for every statistic that counts per month or quarter. */

/** What all of them have, whatever they count. */
export type BucketHead = Pick<StatBucket, 'key' | 'from' | 'to' | 'state'>;

/** The buckets from the first one that logging reaches. Before it nothing was logged, which is not "nothing paid". */
export function loggedBuckets<B extends BucketHead>(buckets: B[]): B[] {
	const first = buckets.findIndex(({ state }) => state !== 'before_first');
	return first < 0 ? [] : buckets.slice(first);
}

/** Whether logging begins after the first bucket of the period: the chart starts later than the period does. */
export const startsLate = (buckets: BucketHead[]): boolean =>
	buckets.length > 0 && buckets[0].state === 'before_first';

/** Whether it has numbers to read: one that is still to come has not, nor has one after the archive of the vehicle. */
export const isReadable = ({ state }: BucketHead): boolean =>
	state === 'over' || state === 'running';

/** For months over more than one calendar year, whose names have no year: where the bars begin and end. */
export function monthsSpan(buckets: BucketHead[]): string | null {
	const shown = loggedBuckets(buckets).filter(isReadable);
	const [first, last] = [shown[0], shown[shown.length - 1]];
	if (!first || first.key.length === 4 || first.key.slice(0, 4) === last.key.slice(0, 4))
		return null;
	return m.stat_note_months_span({ from: bucketName(first), to: bucketName(last) });
}

/** The first day of a month or a quarter; a year is never cut. */
const beginsWhole = ({ key, from }: BucketHead): boolean =>
	key.includes('Q') ? /-(01|04|07|10)-01$/.test(from) : from.endsWith('-01');

/**
 * The first bar is a month or a quarter that the period does not hold from its first day on, although something was logged before (`since`:
 * the first day of the log).
 */
export function cutNote(
	{ grain, stops }: StatPeriod,
	buckets: BucketHead[],
	since: string | null | undefined = stops?.from
): string | null {
	const first = buckets[0];
	const cut =
		(grain === 'months' || grain === 'quarters') &&
		first !== undefined &&
		isReadable(first) &&
		!beginsWhole(first) &&
		!!since &&
		since < first.from;
	if (!cut) return null;
	const date = dayText(first.from);
	return grain === 'quarters' ? m.stat_note_cut_quarter({ date }) : m.stat_note_cut({ date });
}

/** How many rows the table of the quarters, months or years has. */
export const rowsCount = ({ grain }: StatPeriod, count: number): string =>
	grain === 'years'
		? count === 1
			? m.stat_year_one()
			: m.stat_years_count({ count: String(count) })
		: grain === 'quarters'
			? count === 1
				? m.stat_quarter_one()
				: m.stat_quarters_count({ count: String(count) })
			: count === 1
				? m.stat_month_one()
				: m.stat_months_count({ count: String(count) });

/** The name of the first column of that table. */
export const bucketColumn = ({ grain }: StatPeriod): string =>
	grain === 'years'
		? m.stats_year()
		: grain === 'quarters'
			? m.stat_column_quarter()
			: m.stat_column_month();

const monthName = (key: string, style: 'long' | 'short' | 'narrow', year = false) =>
	new Intl.DateTimeFormat(regionLocale(), {
		month: style,
		...(year ? { year: 'numeric' as const } : {}),
		timeZone: 'UTC'
	}).format(new Date(`${key}-01T00:00:00Z`));

const isYear = ({ key }: BucketHead) => key.length === 4;

/** The quarter of "2026-Q4": 4; of a month or a year null. */
const quarterOf = ({ key }: BucketHead): string | null => /^\d{4}-Q([1-4])$/.exec(key)?.[1] ?? null;
/** In whole words, as it is also read aloud: "Q4" is only for the room below a bar. */
const quarterNames: Record<string, (values: { year: string }) => string> = {
	1: m.stat_quarter_1,
	2: m.stat_quarter_2,
	3: m.stat_quarter_3,
	4: m.stat_quarter_4
};

/** "Dezember 2026", "4. Quartal 2026", "2026"; "so far" where it has not ended. */
export function bucketName(bucket: BucketHead): string {
	const quarter = quarterOf(bucket);
	const name = isYear(bucket)
		? bucket.key
		: quarter
			? quarterNames[quarter]({ year: bucket.key.slice(0, 4) })
			: monthName(bucket.key, 'long', true);
	if (bucket.state !== 'running') return name;
	return isYear(bucket) ? m.costs_year_so_far({ year: name }) : `${name} ${m.stats_so_far()}`;
}

/** Below a bar: a month in one letter on the phone, a year in two digits where there are many, a quarter with its year where there are two. */
function barName(bucket: BucketHead, all: BucketHead[], wide: boolean): string {
	if (isYear(bucket)) return all.length > 6 ? `’${bucket.key.slice(2)}` : bucket.key;
	const quarter = quarterOf(bucket);
	if (quarter) {
		const name = m.stat_quarter_short({ quarter });
		const years = new Set(all.map(({ key }) => key.slice(0, 4)));
		// An ordinary space: with very large text the year goes below.
		return years.size > 1 ? `${name} ’${bucket.key.slice(2, 4)}` : name;
	}
	return monthName(bucket.key, wide ? 'short' : 'narrow');
}

/** One bar for each bucket; `read` gives the amount and the two texts of the ones that can be read. An amount of null is not known: a gap. */
export function bucketBars<B extends BucketHead>(
	buckets: B[],
	wide: boolean,
	read: (bucket: B) => { amount: number | null; value: string; spoken: string }
): Bar[] {
	return buckets.map((bucket) => {
		const name = barName(bucket, buckets, wide);
		if (!isReadable(bucket)) return { name, parts: [0], reading: null };
		const { amount, value, spoken } = read(bucket);
		return {
			name,
			parts: [amount ?? 0],
			...(amount === null ? { gap: true } : {}),
			reading: { day: bucketName(bucket), value, spoken: `${bucketName(bucket)}: ${spoken}` }
		};
	});
}

/** The day of a stop: without the year where the page's year says it. */
export const stopDay = (date: string, { year, today }: StatPeriod): string =>
	dayText(date, date.slice(0, 4) !== String(year ?? today.slice(0, 4)));

/** A stop as a bar: its day of the month below it. */
export const dayOfMonth = (date: string): string => String(Number(date.slice(8, 10)));
