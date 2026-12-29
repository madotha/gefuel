import type { SummaryTiles, TileId, VehicleSummary } from '#lib/api/client.ts';
import { priceText } from '#lib/finder/texts.ts';
import { stopCount } from '#lib/history/stops.ts';
import { decimalsOf, formatFixed, regionLocale } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { visitCount } from '#lib/stats/stations.ts';
import type { IconName } from '#lib/ui/index.ts';
import { isWide, opens } from './board.ts';
import { PER_100_KM, daysBetween, dateText, shortDate } from './view.ts';

/**
 * What each tile shows, as texts, from the entry the server made for it. Nothing is calculated here but what is only a way of writing
 * (days since a date, in the older fields). A tile never has a number of its own: it is the number of its page.
 */

type Entry<K extends TileId> = NonNullable<SummaryTiles[K]>;
type Any = NonNullable<SummaryTiles[TileId]>;

export interface Context {
	/** The date of the device. */
	today: string;
	/** Of the vehicle. */
	currency: string;
	/** Its year is over: nothing is "so far". */
	archived?: boolean;
	locale?: string;
}

export interface Link {
	path: (typeof opens)[TileId];
	/** With its `?`. */
	query?: string;
}

export interface PricesShown {
	note: string;
	values: number[];
	description: string;
	/** For the larger chart of the desktop: the day of each value, and the newest value. */
	points: { value: number; day: string }[];
	latest: string;
	/** Each price in words, for the point that is touched. */
	readings: { day: string; value: string; spoken: string }[];
}

export interface BarsShown {
	/** The newest twelve months, oldest first; a month before the first stop has no entry. */
	months: { amount: number; running: boolean }[];
	/** The same in words, for screen readers. */
	description: string;
}

export interface TileShown {
	id: TileId;
	wide: boolean;
	icon: IconName;
	label: string;
	/** The tile's name for screen readers where the label is shortened. */
	spokenLabel?: string;
	value: string;
	unit?: string;
	note?: string;
	/** Read instead of `value` where that is a dash. */
	spoken?: string;
	/** A small line below, where the desktop has room for it. */
	more?: string;
	/** Absent: no number, so nothing to open. */
	link?: Link;
	/** Only `price` with a line. */
	prices?: PricesShown;
	/** Only `fuel_month`. */
	bars?: BarsShown;
}

const DASH = '–';

/** How many decimals the currency writes, two at most. */
export function currencyDigits(currency: string): number {
	try {
		return Math.min(
			2,
			new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions()
				.maximumFractionDigits ?? 2
		);
	} catch {
		return 2;
	}
}

type Missing = NonNullable<Any['missing']>;

const missingTexts: Record<Missing, () => string> = {
	stop: m.tile_missing_stop,
	full_tanks: m.home_needs_two_full,
	prices: m.tile_missing_prices,
	months: m.tile_missing_months,
	stops: m.tile_missing_stops,
	readings: m.tile_missing_readings,
	year_before: m.tile_missing_year_before,
	distance: m.tile_missing_distance,
	costs: m.tile_missing_costs,
	savings: m.tile_missing_savings,
	station: m.tile_missing_station
};

/** What a tile needs that is not there yet, in a few words. A later server may name something this app does not know. */
export const missingText = (missing: Any['missing']): string | undefined =>
	missing ? (missingTexts as Partial<typeof missingTexts>)[missing]?.() : undefined;

/** The page of each tile opens: the number is from there. */
const page = (id: TileId, query?: string): Link => ({
	path: opens[id],
	...(query ? { query } : {})
});

/** The dates of a mean: the last 12 months, or since the log began. */
function periodNote(entry: Any, locale: string): string {
	const since = entry.period?.since;
	return since
		? m.home_period_since({ month: dateText(since, { month: 'long', year: 'numeric' }, locale) })
		: m.home_period_year();
}

const average = (
	entry: Entry<'consumption' | 'fuel_per_100'>,
	unit: string,
	digits: number,
	locale: string
) =>
	entry.value == null
		? {
				value: DASH,
				spoken: m.home_no_value(),
				note: missingText(entry.missing) ?? m.home_needs_two_full()
			}
		: { value: formatFixed(entry.value, digits, locale), unit, note: periodNote(entry, locale) };

const dash = (entry: Any) => ({
	value: DASH,
	spoken: m.home_no_value(),
	note: missingText(entry.missing)
});

/** The line of the newest prices. */
export function pricesShown(
	points: { local_date: string; price_per_l: string }[],
	currency: string,
	today: string,
	locale: string
): PricesShown {
	const number = (value: string) => formatFixed(value, undefined, locale);
	return {
		note: m.home_prices_note({ count: String(points.length), currency }),
		values: points.map((price) => Number(price.price_per_l)),
		// Without the year: there is no room for it below the points.
		points: points.map((price) => ({
			value: Number(price.price_per_l),
			day: dateText(price.local_date, { day: 'numeric', month: 'short' }, locale)
		})),
		latest: number(points[points.length - 1].price_per_l),
		readings: points.map((price) => {
			const day = shortDate(price.local_date, today, locale);
			const value = `${number(price.price_per_l)} ${currency}/L`;
			return { day, value, spoken: m.home_price_on({ price: value, date: day }) };
		}),
		description: m.home_prices_spoken({
			currency,
			prices: points
				.map((price) =>
					m.home_price_on({
						price: number(price.price_per_l),
						date: shortDate(price.local_date, today, locale)
					})
				)
				.join(', ')
		})
	};
}

/** The tile for an entry. */
export function tileShown(id: TileId, entries: SummaryTiles, context: Context): TileShown | null {
	const entry = entries[id];
	if (entry === undefined || entry.state === 'not_possible') return null;
	const { today, currency, archived = false } = context;
	const locale = context.locale ?? regionLocale();
	const number = (value: string, digits?: number) => formatFixed(value, digits, locale);
	// A sum with more decimals than two keeps them, as on the pages (12.345 KWD).
	const money = (value: string) =>
		number(value, Math.max(currencyDigits(currency), decimalsOf(value)));
	const opened = (link: Link): Link | undefined =>
		'value' in entry && entry.value != null ? link : undefined;
	const base = { id, wide: isWide(id) };

	switch (id) {
		case 'consumption': {
			const e = entry as Entry<'consumption'>;
			return {
				...base,
				icon: 'drop',
				label: m.home_average(),
				spokenLabel: m.home_average_spoken(),
				...average(e, PER_100_KM, 1, locale),
				link: opened(page(id))
			};
		}
		case 'fuel_per_100': {
			const e = entry as Entry<'fuel_per_100'>;
			return {
				...base,
				icon: 'route',
				label: m.home_fuel_per_100(),
				spokenLabel: m.home_fuel_per_100_spoken(),
				...average(e, currency, currencyDigits(currency), locale),
				link: opened(page(id))
			};
		}
		case 'since_last': {
			const e = entry as Entry<'since_last'>;
			const days = e.value ?? null;
			const from = e.period?.from;
			return {
				...base,
				icon: 'calendar',
				label: m.home_since_last(),
				...(days === null
					? dash(e)
					: days === 0
						? { value: m.home_today() }
						: { value: number(String(days)), unit: days === 1 ? m.home_day() : m.home_days() }),
				more: from ? m.home_since_note({ date: shortDate(from, today, locale) }) : undefined,
				link: opened(page(id))
			};
		}
		case 'last_30_days': {
			const e = entry as Entry<'last_30_days'>;
			return {
				...base,
				icon: 'chart',
				label: m.home_last_30_days(),
				spokenLabel: m.home_last_30_days_spoken(),
				...(e.value == null ? dash(e) : { value: number(e.value), unit: currency }),
				more: stopCount(e.stop_count),
				link: opened(page(id))
			};
		}
		case 'price': {
			const e = entry as Entry<'price'>;
			const unit = `${e.currency ?? currency}/L`;
			if (e.state === 'ok' && e.points.length >= 2) {
				const prices = pricesShown(e.points, e.currency ?? currency, today, locale);
				return {
					...base,
					icon: 'tag',
					label: m.home_pump_price(),
					value: prices.latest,
					unit,
					note: prices.note,
					prices,
					link: page(id)
				};
			}
			return {
				...base,
				icon: 'tag',
				label: m.home_pump_price(),
				...(e.value == null
					? dash(e)
					: { value: number(e.value), unit, note: missingText(e.missing) })
			};
		}
		case 'fuel_month': {
			const e = entry as Entry<'fuel_month'>;
			const months = e.points.slice(-12).map((month) => ({
				amount: Number(month.paid_total),
				running: month.running,
				name: dateText(`${month.month}-01`, { month: 'long', year: 'numeric' }, locale),
				text: `${money(month.paid_total)}`
			}));
			return {
				...base,
				icon: 'chart',
				label: m.tile_fuel_month(),
				...(e.value == null
					? dash(e)
					: {
							value: money(e.value),
							unit: currency,
							note: `${m.tile_per_month()} · ${periodNote(e, locale)}`
						}),
				bars: {
					months: months.map(({ amount, running }) => ({ amount, running })),
					description:
						months.length === 0
							? ''
							: m.tile_months_spoken({
									currency,
									months: months.map(({ name, text }) => `${name}: ${text}`).join(', ')
								})
				},
				link: opened(page(id))
			};
		}
		case 'per_tank': {
			const e = entry as Entry<'per_tank'>;
			return {
				...base,
				icon: 'route',
				label: m.tile_per_tank(),
				...(e.value == null
					? dash(e)
					: { value: number(e.value, 0), unit: 'km', note: periodNote(e, locale) }),
				link: opened(page(id))
			};
		}
		case 'year_compare': {
			const e = entry as Entry<'year_compare'>;
			const year = (e.period?.to ?? today).slice(0, 4);
			const before = e.compared;
			const notes = [
				archived ? '' : m.stats_so_far(),
				before
					? m.tile_year_before({ year: String(Number(year) - 1), amount: money(before.paid_total) })
					: (missingText(e.missing) ?? '')
			].filter((note) => note !== '');
			return {
				...base,
				icon: 'calendar',
				label: m.tile_year_compare({ year }),
				spokenLabel: m.tile_year_compare_spoken({ year }),
				...(e.value == null
					? dash(e)
					: { value: money(e.value), unit: currency, note: notes.join(' · ') }),
				link: opened(page(id, `?year=${year}`))
			};
		}
		case 'costs_year': {
			const e = entry as Entry<'costs_year'>;
			return {
				...base,
				icon: 'coin',
				label: m.tile_costs_year({ year: String(e.year) }),
				...(e.value == null
					? dash(e)
					: {
							value: money(e.value),
							unit: currency,
							note: m.tile_of_fuel({ amount: money(e.fuel_total) })
						}),
				link: opened(page(id))
			};
		}
		case 'cost_per_km': {
			const e = entry as Entry<'cost_per_km'>;
			return {
				...base,
				icon: 'coin',
				label: m.tile_cost_per_km(),
				spokenLabel: m.tile_cost_per_km_spoken(),
				...(e.value == null
					? dash(e)
					: {
							value: number(e.value, 2),
							unit: `${currency}/km`,
							note: archived ? String(e.year) : m.costs_year_so_far({ year: String(e.year) })
						}),
				link: opened(page(id))
			};
		}
		case 'distance': {
			const e = entry as Entry<'distance'>;
			return {
				...base,
				icon: 'vehicle',
				label: m.tile_distance(),
				spokenLabel: m.tile_distance_spoken(),
				...(e.value == null
					? dash(e)
					: { value: number(e.value, 0), unit: 'km', note: periodNote(e, locale) }),
				link: opened(page(id))
			};
		}
		case 'savings': {
			const e = entry as Entry<'savings'>;
			const year = (e.period?.to ?? today).slice(0, 4);
			const notes = [
				archived ? '' : m.stats_so_far(),
				e.saved_percent == null ? '' : m.tile_saved_share({ percent: number(e.saved_percent, 1) })
			].filter((note) => note !== '');
			return {
				...base,
				icon: 'coin',
				label: m.tile_savings({ year }),
				spokenLabel: m.tile_savings_spoken({ year }),
				...(e.value == null
					? dash(e)
					: { value: money(e.value), unit: currency, note: notes.join(' · ') }),
				link: opened(page(id, `?year=${year}`))
			};
		}
		case 'stations': {
			const { station, ...e } = entry as Entry<'stations'>;
			const price = station && priceText(station);
			return {
				...base,
				icon: 'pin',
				label: m.tile_stations(),
				...(e.value == null || !station
					? dash(entry)
					: {
							value: e.value,
							// A price never stands without its date.
							note: [
								visitCount(station.visits),
								price && station.last_price_date
									? m.home_price_on({
											price,
											date: shortDate(station.last_price_date, today, locale)
										})
									: ''
							]
								.filter((part) => part !== '')
								.join(' · ')
						}),
				link: opened(page(id))
			};
		}
	}
}

/** The tiles in their order; one that has nothing to show is left out. */
export const tilesShown = (
	ids: readonly TileId[],
	entries: SummaryTiles,
	context: Context
): TileShown[] => ids.flatMap((id) => tileShown(id, entries, context) ?? []);

/**
 * Stands in while the numbers load: usual lengths, so the tiles have the size they will have. Never visible, and hidden from screen
 * readers (Dashboard.svelte).
 */
export function placeholderTile(id: TileId, currency: string): TileShown {
	const year = m.home_period_year();
	const icons: Record<TileId, IconName> = {
		consumption: 'drop',
		fuel_per_100: 'route',
		since_last: 'calendar',
		last_30_days: 'chart',
		price: 'tag',
		fuel_month: 'chart',
		per_tank: 'route',
		year_compare: 'calendar',
		costs_year: 'coin',
		cost_per_km: 'coin',
		distance: 'vehicle',
		savings: 'coin',
		stations: 'pin'
	};
	/** The lines of each tile as they will be: a number with its unit, and a note where the tile has one. */
	const lines: Record<TileId, { value: string; unit?: string; note?: string; more?: string }> = {
		consumption: { value: '0.0', unit: PER_100_KM, note: year },
		fuel_per_100: { value: '00.00', unit: currency, note: year },
		since_last: { value: '0', unit: m.home_days(), more: '00.' },
		last_30_days: { value: '000.00', unit: currency, more: '0' },
		price: { value: '0.000', unit: `${currency}/L` },
		fuel_month: { value: '000.00', unit: currency, note: `${m.tile_per_month()} · ${year}` },
		per_tank: { value: '000', unit: 'km', note: year },
		year_compare: {
			value: '0000.00',
			unit: currency,
			note: `${m.stats_so_far()} · ${m.tile_year_before({ year: '0000', amount: '0000.00' })}`
		},
		costs_year: {
			value: '0000.00',
			unit: currency,
			note: m.tile_of_fuel({ amount: '0000.00' })
		},
		cost_per_km: {
			value: '0.00',
			unit: `${currency}/km`,
			note: m.costs_year_so_far({ year: '0000' })
		},
		distance: { value: '00000', unit: 'km', note: year },
		savings: {
			value: '00.00',
			unit: currency,
			note: `${m.stats_so_far()} · ${m.tile_saved_share({ percent: '0.0' })}`
		},
		stations: {
			value: 'Mmmmmmmmm',
			note: `${visitCount(10)} · ${m.home_price_on({ price: `0.000 ${currency}/L`, date: '00. Mmm.' })}`
		}
	};
	const prices: PricesShown = {
		note: m.home_prices_note({ count: '6', currency }),
		values: [],
		description: '',
		points: [],
		latest: '',
		// Takes the room of the longest one.
		readings: [{ day: '00. Mmm. 0000', value: `0.000 ${currency}/L`, spoken: '' }]
	};
	return {
		id,
		wide: isWide(id),
		icon: icons[id],
		label:
			id === 'year_compare'
				? m.tile_year_compare({ year: '0000' })
				: id === 'costs_year'
					? m.tile_costs_year({ year: '0000' })
					: id === 'savings'
						? m.tile_savings({ year: '0000' })
						: tileName(id),
		...lines[id],
		...(id === 'price' ? { prices } : {}),
		...(id === 'fuel_month' ? { bars: { months: [], description: '' } } : {})
	};
}

/** The name of a tile in the list, and where the tile has no number of its own to name. */
export function tileName(id: TileId): string {
	switch (id) {
		case 'consumption':
			return m.home_average();
		case 'fuel_per_100':
			return m.home_fuel_per_100();
		case 'since_last':
			return m.home_since_last();
		case 'last_30_days':
			return m.home_last_30_days();
		case 'price':
			return m.home_pump_price();
		case 'fuel_month':
			return m.tile_fuel_month();
		case 'per_tank':
			return m.tile_per_tank();
		case 'year_compare':
			return m.tile_name_year_compare();
		case 'costs_year':
			return m.tile_name_costs_year();
		case 'cost_per_km':
			return m.tile_cost_per_km();
		case 'distance':
			return m.tile_distance();
		case 'savings':
			return m.tile_name_savings();
		case 'stations':
			return m.tile_stations();
	}
}

/** One short sentence for the list of tiles that are not on the overview yet. */
export function tileHint(id: TileId): string {
	switch (id) {
		case 'consumption':
			return m.tile_hint_consumption();
		case 'fuel_per_100':
			return m.tile_hint_fuel_per_100();
		case 'since_last':
			return m.tile_hint_since_last();
		case 'last_30_days':
			return m.tile_hint_last_30_days();
		case 'price':
			return m.tile_hint_price();
		case 'fuel_month':
			return m.tile_hint_fuel_month();
		case 'per_tank':
			return m.tile_hint_per_tank();
		case 'year_compare':
			return m.tile_hint_year_compare();
		case 'costs_year':
			return m.tile_hint_costs_year();
		case 'cost_per_km':
			return m.tile_hint_cost_per_km();
		case 'distance':
			return m.tile_hint_distance();
		case 'savings':
			return m.tile_hint_savings();
		case 'stations':
			return m.tile_hint_stations();
	}
}

/**
 * The entries an older server makes up for the tiles it knows: from the fields of the summary that were always there. Then the
 * overview is built the same way whatever the server is.
 */
export function classicTiles(summary: VehicleSummary): SummaryTiles {
	const { averages, last_stop: last, last_30_days: recent, recent_prices: prices } = summary;
	const today = averages.to;
	const since = averages.full_period || !averages.from ? null : averages.from;
	const period = { from: averages.from ?? today, to: today, since };
	const mean = (value: string | null | undefined) => ({
		state: value == null ? ('too_little' as const) : ('ok' as const),
		missing: value == null ? ('full_tanks' as const) : null,
		period,
		distance_km: averages.distance_km,
		segment_count: averages.segment_count,
		value: value ?? null
	});
	const line = prices.length >= 2;
	return {
		consumption: mean(averages.l_per_100km),
		fuel_per_100: mean(averages.cost_per_100km),
		...(last
			? {
					since_last: {
						state: 'ok' as const,
						period: { from: last.local_date, to: today },
						value: daysBetween(last.local_date, today)
					}
				}
			: {}),
		last_30_days: {
			state: 'ok' as const,
			period: { from: today, to: today },
			stop_count: recent.stop_count,
			value: recent.paid_total
		},
		price: {
			state: line ? ('ok' as const) : ('too_little' as const),
			missing: line ? null : prices.length === 0 ? ('stop' as const) : ('prices' as const),
			currency: prices[0]?.currency ?? null,
			points: prices.map(({ stop_id, local_date, price_per_l }) => ({
				stop_id,
				local_date,
				price_per_l
			})),
			value: prices.at(-1)?.price_per_l ?? null
		}
	};
}
