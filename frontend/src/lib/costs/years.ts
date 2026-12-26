import type { CostPeriod, CostYear, CostYears } from '#lib/api/client.ts';
import { dec, divRound, formatDecimal, isPositive } from '#lib/calc/index.ts';
import { decimalsOf, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { formatExact } from '#lib/history/stops.ts';
import type { Bar } from '#lib/ui/MonthBars.svelte';
import { groupName } from './categories.ts';

/** What the page "Costs" shows of the server's numbers. */

/** The vehicle has other costs than fuel, in whichever year. */
export const hasOther = ({ years }: CostYears): boolean =>
	years.some(({ cost_count }) => cost_count > 0);

/** The year of the address, if there is one like it, else the newest. */
export const yearOf = ({ years }: CostYears, wanted: string | null): CostYear | null =>
	years.find(({ year }) => String(year) === wanted) ?? years.at(0) ?? null;

export interface Part {
	key: string;
	name: string;
	/** Exact decimal string. */
	total: string;
	/** Of the whole, 0 to 1; only for drawing. */
	share: number;
}

/** The parts of a year: fuel first, then the groups. Without an amount there is no part. */
export function partsOf(year: CostPeriod): Part[] {
	const whole = Number(year.total);
	return [
		{ key: 'fuel', name: m.cost_group_fuel(), total: year.fuel_total },
		...year.groups.map(({ group, total }) => ({ key: group, name: groupName(group), total }))
	]
		.filter(({ total }) => isPositive(dec(total)))
		.map((part) => ({ ...part, share: Number(part.total) / whole }));
}

/** How many months of a year count: the year that runs ends with this month. */
export const monthsUntil = (year: number, today: string): number =>
	String(year) === today.slice(0, 4) ? Number(today.slice(5, 7)) : 12;

/**
 * What a month cost on average, from the first month with something in the vehicle's first year (else January) to the last one that
 * counts. Null when that is no whole month yet.
 */
export function perMonth({ years }: CostYears, year: CostYear, today: string): string | null {
	const last = monthsUntil(year.year, today);
	const begun = year.months.findIndex((month) => month.stop_count + month.cost_count > 0);
	const first = year === years.at(-1) ? Math.max(0, begun) : 0;
	const count = last - first;
	if (count < 1) return null;
	return formatDecimal(divRound(dec(year.total), dec(String(count)), decimalsOf(year.total)));
}

const monthName = (month: string, style: 'long' | 'short' | 'narrow', year = false) =>
	new Intl.DateTimeFormat(regionLocale(), {
		month: style,
		...(year ? { year: 'numeric' as const } : {}),
		timeZone: 'UTC'
	}).format(new Date(`${month}-01T00:00:00Z`));

/**
 * The bars of a year, January to December; months that are still to come have a name and nothing to read. `split`: fuel and the rest
 * apart, `wide`: there is room for both numbers and for longer names.
 */
export function monthBars(
	year: CostYear,
	currency: string,
	today: string,
	split: boolean,
	wide: boolean
): Bar[] {
	const last = monthsUntil(year.year, today);
	return year.months.map((month, index) => {
		const total = `${formatExact(month.total)} ${currency}`;
		const both = m.history_month_split({
			fuel: formatExact(month.fuel_total),
			costs: formatExact(month.other_total)
		});
		const day = monthName(month.month, 'long');
		return {
			name: monthName(month.month, wide ? 'short' : 'narrow'),
			parts: split ? [Number(month.fuel_total), Number(month.other_total)] : [Number(month.total)],
			reading:
				index < last
					? {
							day,
							value: split && wide ? `${both} ${currency}` : total,
							spoken: [`${monthName(month.month, 'long', true)}: ${total}`, split && both]
								.filter(Boolean)
								.join(', ')
						}
					: null
		};
	});
}
