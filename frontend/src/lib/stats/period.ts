import type { PeriodChoice, StatPeriod } from '#lib/api/client.ts';
import { regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';

/** The period of a statistic: in the address, and in words. */

/** The period of an address. Without one, or with one that nobody knows: the last 12 months. */
export function periodOf(query: Pick<URLSearchParams, 'get'>): PeriodChoice {
	const year = query.get('year') ?? '';
	// The years the server takes.
	if (/^\d{4}$/.test(year) && Number(year) >= 1886) return Number(year);
	const name = query.get('period');
	return name === '3m' || name === 'all' ? name : '12m';
}

/** The other way round; the last 12 months need no word. */
export const periodQuery = (period: PeriodChoice): string =>
	typeof period === 'number' ? `?year=${period}` : period === '12m' ? '' : `?period=${period}`;

/** "12. Dez. 2026", without the year where the text around it says it. */
export const dayText = (date: string, year = true, locale: string = regionLocale()): string =>
	new Intl.DateTimeFormat(locale, {
		day: 'numeric',
		month: 'short',
		...(year ? { year: 'numeric' as const } : {}),
		timeZone: 'UTC'
	}).format(new Date(`${date}T00:00:00Z`));

/**
 * The dates that the numbers are about. `today`: the date of the device, so an older answer never says "until today". A period from before
 * the first stop begins with that stop.
 */
export function spanText(period: StatPeriod, today: string): string {
	const { span, stops, year } = period;
	const now = period.today === today;
	if (year != null && !period.running) return String(year);
	if (year != null && now) return m.costs_year_so_far({ year: String(year) });
	if (!span) return '';
	const begins = stops && stops.from > span.from && stops.from <= span.to;
	const from = dayText(begins ? stops.from : span.from);
	// Everything of an archived vehicle ends before today.
	if (now && span.to >= today && (begins || period.name === 'all'))
		return m.stat_since({ date: from });
	if (now && span.to >= today) return m.stat_until_today({ date: from });
	// A year that was running then goes on after the day of the answer.
	return m.stat_from_to({ from, to: dayText(year != null ? period.today : span.to) });
}

/** Logging began after the first day of the span compared with: its sums miss something, a mean does not. */
export const beganInside = ({ compared, stops }: StatPeriod): boolean =>
	!!compared && !!stops && stops.from > compared.from;

/** What the span compared with is called. */
export function comparedText(period: StatPeriod): string {
	const { compared, stops, year } = period;
	if (!compared) return '';
	const name =
		year != null
			? // A running year, or the one in which the vehicle was archived.
				!compared.to.endsWith('-12-31')
				? m.stat_year_until({
						year: compared.from.slice(0, 4),
						date: dayText(compared.to, false)
					})
				: compared.from.slice(0, 4)
			: period.name === '3m'
				? m.stat_before_3m()
				: m.stat_before_12m();
	return stops && beganInside(period)
		? m.stat_logged_since({ span: name, date: dayText(stops.from) })
		: name;
}
