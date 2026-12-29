import type { StatBucket, StatPeriod } from '#lib/api/client.ts';
import { regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import type { Bar } from '#lib/ui/MonthBars.svelte';
import { dayText } from './period.ts';

/** The months or years of a statistic as bars and as table rows: the same for every statistic that counts per month. */

/** The buckets from the first one that logging reaches. Before it nothing was logged, which is not "nothing paid". */
export function loggedBuckets(buckets: StatBucket[]): StatBucket[] {
	const first = buckets.findIndex(({ state }) => state !== 'before_first');
	return first < 0 ? [] : buckets.slice(first);
}

/** Whether logging begins after the first bucket of the period: the chart starts later than the period does. */
export const startsLate = (buckets: StatBucket[]): boolean =>
	buckets.length > 0 && buckets[0].state === 'before_first';

/** Whether it has numbers to read: one that is still to come has not, nor has one after the archive of the vehicle. */
export const isReadable = ({ state }: StatBucket): boolean =>
	state === 'over' || state === 'running';

/** For months over more than one calendar year, whose names have no year: where the bars begin and end. */
export function monthsSpan(buckets: StatBucket[]): string | null {
	const shown = loggedBuckets(buckets).filter(isReadable);
	const [first, last] = [shown[0], shown[shown.length - 1]];
	if (!first || first.key.length === 4 || first.key.slice(0, 4) === last.key.slice(0, 4))
		return null;
	return m.stat_note_months_span({ from: bucketName(first), to: bucketName(last) });
}

/** The first bar is a month that the period does not hold from its first day on, although something was logged before. */
export function cutNote({ grain, stops }: StatPeriod, buckets: StatBucket[]): string | null {
	const first = buckets[0];
	const cut =
		grain === 'months' &&
		first !== undefined &&
		isReadable(first) &&
		!first.from.endsWith('-01') &&
		!!stops &&
		stops.from < first.from;
	return cut ? m.stat_note_cut({ date: dayText(first.from) }) : null;
}

/** How many rows the table of the months or years has. */
export const rowsCount = ({ grain }: StatPeriod, count: number): string =>
	grain === 'years'
		? count === 1
			? m.stat_year_one()
			: m.stat_years_count({ count: String(count) })
		: count === 1
			? m.stat_month_one()
			: m.stat_months_count({ count: String(count) });

const monthName = (key: string, style: 'long' | 'short' | 'narrow', year = false) =>
	new Intl.DateTimeFormat(regionLocale(), {
		month: style,
		...(year ? { year: 'numeric' as const } : {}),
		timeZone: 'UTC'
	}).format(new Date(`${key}-01T00:00:00Z`));

const isYear = ({ key }: StatBucket) => key.length === 4;

/** "Dezember 2026", "2026"; "so far" where it has not ended. */
export function bucketName(bucket: StatBucket): string {
	const name = isYear(bucket) ? bucket.key : monthName(bucket.key, 'long', true);
	if (bucket.state !== 'running') return name;
	return isYear(bucket) ? m.costs_year_so_far({ year: name }) : `${name} ${m.stats_so_far()}`;
}

/** Below a bar: a month in one letter on the phone, a year in two digits where there are many. */
function barName(bucket: StatBucket, count: number, wide: boolean): string {
	if (isYear(bucket)) return count > 6 ? `’${bucket.key.slice(2)}` : bucket.key;
	return monthName(bucket.key, wide ? 'short' : 'narrow');
}

/** One bar for each bucket; `read` gives the amount and the two texts of the ones that can be read. */
export function bucketBars(
	buckets: StatBucket[],
	wide: boolean,
	read: (bucket: StatBucket) => { amount: number; value: string; spoken: string }
): Bar[] {
	return buckets.map((bucket) => {
		if (!isReadable(bucket))
			return { name: barName(bucket, buckets.length, wide), parts: [0], reading: null };
		const { amount, value, spoken } = read(bucket);
		return {
			name: barName(bucket, buckets.length, wide),
			parts: [amount],
			reading: { day: bucketName(bucket), value, spoken: `${bucketName(bucket)}: ${spoken}` }
		};
	});
}

/** The day of a stop: without the year where the page's year says it. */
export const stopDay = (date: string, { year, today }: StatPeriod): string =>
	dayText(date, date.slice(0, 4) !== String(year ?? today.slice(0, 4)));

/** A stop as a bar: its day of the month below it. */
export const dayOfMonth = (date: string): string => String(Number(date.slice(8, 10)));
