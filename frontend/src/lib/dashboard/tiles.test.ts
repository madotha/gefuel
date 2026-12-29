import { describe, expect, it } from 'vitest';
import type { SummaryTiles, TileId, VehicleSummary } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { isWide, tileIds } from './board.ts';
import {
	classicTiles,
	currencyDigits,
	missingText,
	placeholderTile,
	tileHint,
	tileName,
	tileShown,
	tilesShown
} from './tiles.ts';

const context = { today: '2026-12-22', currency: 'CHF', locale: 'en-GB' };
const period = { from: '2025-12-23', to: '2026-12-22', since: null };

const shown = (
	id: TileId,
	entries: SummaryTiles,
	changes: Partial<typeof context & { archived: boolean }> = {}
) => {
	const tile = tileShown(id, entries, { ...context, ...changes });
	if (!tile) throw new Error(`no tile ${id}`);
	return tile;
};

describe('the five older tiles', () => {
	const entries = {
		consumption: {
			state: 'ok',
			period,
			distance_km: '1000',
			segment_count: 5,
			value: '6.80'
		},
		fuel_per_100: { state: 'ok', period, distance_km: '1000', segment_count: 5, value: '12.58' },
		since_last: { state: 'ok', period: { from: '2026-12-13', to: '2026-12-22' }, value: 9 },
		last_30_days: { state: 'ok', stop_count: 2, value: '1189.06' }
	} as SummaryTiles;

	it('show the number of the server in the browser’s format, with its dates', () => {
		expect(shown('consumption', entries)).toMatchObject({
			value: '6.8',
			unit: 'L/100\u00a0km',
			note: m.home_period_year(),
			link: { path: '/stats/consumption' }
		});
		expect(shown('fuel_per_100', entries)).toMatchObject({
			value: '12.58',
			unit: 'CHF',
			link: { path: '/stats/fuel-costs' }
		});
		expect(shown('since_last', entries)).toMatchObject({
			value: '9',
			unit: m.home_days(),
			more: m.home_since_note({ date: '13 Dec' }),
			link: { path: '/stats/stops' }
		});
		expect(shown('last_30_days', entries)).toMatchObject({
			value: '1,189.06',
			unit: 'CHF',
			more: m.history_month_count({ count: '2' })
		});
		expect(tileShown('consumption', entries, { ...context, locale: 'de-DE' })?.value).toBe('6,8');
	});

	it('say the month since when the log began inside the dates', () => {
		const since = {
			...entries,
			consumption: { ...entries.consumption, period: { ...period, since: '2026-09-03' } }
		} as SummaryTiles;
		expect(shown('consumption', since).note).toBe(m.home_period_since({ month: 'September 2026' }));
	});

	it('show a dash and what is missing, never a number, and open nothing', () => {
		const little = {
			consumption: { state: 'too_little', missing: 'full_tanks', period, value: null }
		} as unknown as SummaryTiles;
		const tile = shown('consumption', little);
		expect(tile).toMatchObject({
			value: '–',
			spoken: m.home_no_value(),
			note: m.home_needs_two_full(),
			link: undefined
		});
	});

	it('say today and one day', () => {
		const since = (value: number) =>
			shown('since_last', { since_last: { state: 'ok', value } } as SummaryTiles);
		expect(since(0).value).toBe(m.home_today());
		expect(since(0).unit).toBeUndefined();
		expect(since(1)).toMatchObject({ value: '1', unit: m.home_day() });
	});

	it('keep the currency of the vehicle and none of its decimals when it has none', () => {
		const yen = { ...context, currency: 'JPY' };
		expect(tileShown('fuel_per_100', entries, yen)?.value).toBe('13');
		expect(currencyDigits('JPY')).toBe(0);
		expect(currencyDigits('CHF')).toBe(2);
		expect(currencyDigits('not a currency')).toBe(2);
	});

	it('are left out when the server says it is not possible, or sent no entry', () => {
		expect(tileShown('price', entries, context)).toBeNull();
		expect(
			tileShown('per_tank', { per_tank: { state: 'not_possible' } } as SummaryTiles, context)
		).toBeNull();
	});
});

describe('the price', () => {
	const points = [
		{ stop_id: 'a', local_date: '2026-11-30', price_per_l: '1.799' },
		{ stop_id: 'b', local_date: '2026-12-13', price_per_l: '1.839' }
	];
	const tile = (value: SummaryTiles['price']) => shown('price', { price: value } as SummaryTiles);

	it('is a wide tile with a line from two prices on, which opens its page', () => {
		const t = tile({ state: 'ok', currency: 'EUR', points, value: '1.839' });
		expect(t.wide).toBe(true);
		expect(t.prices?.values).toEqual([1.799, 1.839]);
		expect(t.prices?.latest).toBe('1.839');
		expect(t.prices?.points).toEqual([
			{ value: 1.799, day: '30 Nov' },
			{ value: 1.839, day: '13 Dec' }
		]);
		expect(t.prices?.readings[0]).toEqual({
			day: '30 Nov',
			value: '1.799 EUR/L',
			spoken: m.home_price_on({ price: '1.799 EUR/L', date: '30 Nov' })
		});
		expect(t.prices?.description).toContain('1.799');
		expect(t.link).toEqual({ path: '/stats/price' });
	});

	it('is a tile with the one price and what is missing, and no link, below two prices', () => {
		const t = tile({
			state: 'too_little',
			missing: 'prices',
			currency: 'EUR',
			points: [points[1]],
			value: '1.839'
		});
		expect(t).toMatchObject({
			wide: true,
			value: '1.839',
			unit: 'EUR/L',
			note: m.tile_missing_prices()
		});
		expect(t.prices).toBeUndefined();
		expect(t.link).toBeUndefined();
		expect(tile({ state: 'too_little', missing: 'stop', points: [], value: null }).value).toBe('–');
	});
});

describe('the new tiles', () => {
	it('shows fuel per month as the mean and the newest twelve months as bars', () => {
		const points = Array.from({ length: 13 }, (_, at) => ({
			month: `2026-${String(Math.max(1, at)).padStart(2, '0')}`,
			paid_total: String(100 + at),
			running: at === 12
		}));
		const t = shown('fuel_month', {
			fuel_month: { state: 'ok', month_count: 12, period, value: '115.46', points }
		} as unknown as SummaryTiles);
		expect(t).toMatchObject({
			wide: true,
			value: '115.46',
			unit: 'CHF',
			link: { path: '/stats/fuel-costs' }
		});
		expect(t.note).toContain(m.tile_per_month());
		expect(t.bars?.months).toHaveLength(12);
		// The oldest month, a cut one, is only on the page.
		expect(t.bars?.months[0].amount).toBe(101);
		expect(t.bars?.months[11]).toEqual({ amount: 112, running: true });
		expect(t.bars?.description).toContain('112.00');
	});

	it('keeps the bars when the mean is not there yet', () => {
		const t = shown('fuel_month', {
			fuel_month: {
				state: 'too_little',
				missing: 'months',
				month_count: 2,
				period,
				value: null,
				points: [{ month: '2026-11', paid_total: '50.00', running: false }]
			}
		} as unknown as SummaryTiles);
		expect(t).toMatchObject({ value: '–', note: m.tile_missing_months(), link: undefined });
		expect(t.bars?.months).toHaveLength(1);
	});

	it('shows the kilometres per tank as the middle of the ways', () => {
		const t = shown(
			'per_tank',
			{ per_tank: { state: 'ok', count: 8, period, value: '523.5' } } as SummaryTiles,
			{}
		);
		expect(t).toMatchObject({ value: '524', unit: 'km', link: { path: '/stats/stops' } });
		expect(
			shown('per_tank', {
				per_tank: { state: 'too_little', missing: 'stops', count: 0, period, value: null }
			} as SummaryTiles).note
		).toBe(m.tile_missing_stops());
	});

	it('says in its name that the year comparison is about fuel, and opens the fuel page of the year', () => {
		const entry = (changes = {}) =>
			({
				year_compare: {
					state: 'ok',
					stop_count: 12,
					period: { from: '2026-01-01', to: '2026-12-22' },
					value: '1385.47',
					compared: { from: '2025-01-01', to: '2025-12-22', paid_total: '1451.90', stop_count: 14 },
					...changes
				}
			}) as unknown as SummaryTiles;
		const t = shown('year_compare', entry());
		expect(t.label).toBe(m.tile_year_compare({ year: '2026' }));
		expect(t.label).toMatch(/tanken|fuel/i);
		expect(t.value).toBe('1,385.47');
		expect(t.note).toContain(m.stats_so_far());
		expect(t.note).toContain('1,451.90');
		expect(t.link).toEqual({ path: '/stats/fuel-costs', query: '?year=2026' });
		// The year of an archived vehicle is over.
		expect(shown('year_compare', entry(), { archived: true }).note).not.toContain(m.stats_so_far());
		// Without the year before: this year's amount stays, and what is missing is said.
		const alone = shown(
			'year_compare',
			entry({ state: 'too_little', missing: 'year_before', compared: null })
		);
		expect(alone).toMatchObject({ value: '1,385.47' });
		expect(alone.note).toContain(m.tile_missing_year_before());
	});

	it('shows all costs of the year with the part that is fuel, and opens the costs', () => {
		const t = shown('costs_year', {
			costs_year: {
				state: 'ok',
				year: 2026,
				value: '3482.00',
				fuel_total: '1385.47',
				other_total: '2096.53'
			}
		} as SummaryTiles);
		expect(t).toMatchObject({
			label: m.tile_costs_year({ year: '2026' }),
			value: '3,482.00',
			unit: 'CHF'
		});
		expect(t.note).toBe(m.tile_of_fuel({ amount: '1,385.47' }));
		expect(t.link).toEqual({ path: '/costs' });
	});

	it('shows the costs per kilometre with the year so far, and without "so far" when it is over', () => {
		const entries = {
			cost_per_km: { state: 'ok', year: 2026, value: '0.25', driven_km: '14080' }
		} as SummaryTiles;
		expect(shown('cost_per_km', entries)).toMatchObject({
			value: '0.25',
			unit: 'CHF/km',
			note: m.costs_year_so_far({ year: '2026' })
		});
		expect(shown('cost_per_km', entries, { archived: true }).note).toBe('2026');
		const little = {
			cost_per_km: { state: 'too_little', missing: 'distance', year: 2026, value: null }
		} as SummaryTiles;
		expect(shown('cost_per_km', little)).toMatchObject({
			value: '–',
			note: m.tile_missing_distance(),
			link: undefined
		});
	});
});

describe('the tiles of 0.18.0', () => {
	it('shows the kilometres of the last 12 months', () => {
		const t = shown('distance', {
			distance: { state: 'ok', way_count: 9, period, value: '7812.4' }
		} as SummaryTiles);
		expect(t).toMatchObject({
			wide: false,
			value: '7,812',
			unit: 'km',
			note: m.home_period_year(),
			link: { path: '/stats/distance' }
		});
	});

	it('shows the savings of the year with their share, also below zero, and opens that year', () => {
		const entry = (value: string, saved_percent: string | null) =>
			({
				savings: {
					state: 'ok',
					period: { from: '2026-01-01', to: '2026-12-31' },
					value,
					discount_total: '0.00',
					rest_total: value,
					saved_percent
				}
			}) as SummaryTiles;
		const t = shown('savings', entry('42.5', '3.2'));
		expect(t).toMatchObject({
			label: m.tile_savings({ year: '2026' }),
			value: '42.50',
			unit: 'CHF',
			link: { path: '/stats/savings', query: '?year=2026' }
		});
		expect(t.note).toBe(`${m.stats_so_far()} · ${m.tile_saved_share({ percent: '3.2' })}`);
		expect(shown('savings', entry('-0.02', null))).toMatchObject({
			value: '-0.02',
			note: m.stats_so_far()
		});
		expect(shown('savings', entry('42.5', '3.2'), { archived: true }).note).not.toContain(
			m.stats_so_far()
		);
	});

	it('names the most visited station, with a price only beside its date', () => {
		const station = {
			name: 'Tankstelle Nord',
			visits: 12,
			last_visit: '2026-12-20',
			last_price_per_l: '1.839',
			last_price_date: '2026-12-13',
			last_currency: 'EUR'
		};
		const entry = (changes = {}) =>
			({
				stations: {
					state: 'ok',
					period,
					value: station.name,
					station_count: 3,
					station: { ...station, ...changes }
				}
			}) as SummaryTiles;
		const t = shown('stations', entry());
		expect(t).toMatchObject({
			wide: true,
			value: 'Tankstelle Nord',
			link: { path: '/stats/stations' }
		});
		expect(t.note).toContain('EUR');
		expect(t.note).toContain('13 Dec');
		const free = shown('stations', entry({ last_price_per_l: null, last_price_date: null }));
		expect(free.note).toBe(m.stat_visits({ count: '12' }));
		expect(
			shown('stations', {
				stations: { state: 'too_little', missing: 'station', station_count: 0, value: null }
			} as SummaryTiles)
		).toMatchObject({ value: '–', note: m.tile_missing_station(), link: undefined });
	});
});

describe('names, hints and the placeholders', () => {
	it('has a name and a hint for every tile, and a placeholder of the right size', () => {
		for (const id of tileIds) {
			expect(tileName(id), id).not.toBe('');
			expect(tileHint(id), id).not.toBe('');
			const tile = placeholderTile(id, 'CHF');
			expect(tile.wide, id).toBe(isWide(id));
			expect(Boolean(tile.prices), id).toBe(id === 'price');
			expect(Boolean(tile.bars), id).toBe(id === 'fuel_month');
		}
	});

	it('has a text for everything that can be missing', () => {
		for (const missing of [
			'stop',
			'full_tanks',
			'prices',
			'months',
			'stops',
			'readings',
			'year_before',
			'distance',
			'costs',
			'savings',
			'station'
		] as const)
			expect(missingText(missing), missing).toBeTruthy();
		expect(missingText(null)).toBeUndefined();
		// What a later server may name.
		expect(missingText('from_the_future' as never)).toBeUndefined();
	});

	it('makes the tiles in their order and leaves out those without one', () => {
		const entries = {
			price: { state: 'not_possible' },
			since_last: { state: 'ok', value: 3 }
		} as SummaryTiles;
		expect(
			tilesShown(['price', 'since_last', 'per_tank'], entries, context).map(({ id }) => id)
		).toEqual(['since_last']);
	});
});

describe('the older fields of an older server', () => {
	const summary = {
		currency: 'CHF',
		stop_count: 6,
		last_stop: { local_date: '2026-12-13' },
		averages: {
			from: '2025-12-22',
			to: '2026-12-22',
			full_period: true,
			distance_km: '1000',
			segment_count: 5,
			l_per_100km: '6.80',
			cost_per_100km: null
		},
		last_30_days: { paid_total: '1189.06', stop_count: 2 },
		recent_prices: [
			{ stop_id: 's5', local_date: '2026-11-30', price_per_l: '1.799', currency: 'CHF' },
			{ stop_id: 's6', local_date: '2026-12-13', price_per_l: '1.839', currency: 'CHF' }
		]
	} as unknown as VehicleSummary;

	it('make the same tiles', () => {
		const entries = classicTiles(summary);
		expect(Object.keys(entries).sort()).toEqual([
			'consumption',
			'fuel_per_100',
			'last_30_days',
			'price',
			'since_last'
		]);
		expect(shown('consumption', entries).value).toBe('6.8');
		expect(shown('fuel_per_100', entries)).toMatchObject({
			value: '–',
			note: m.home_needs_two_full()
		});
		expect(shown('since_last', entries).value).toBe('9');
		expect(shown('last_30_days', entries).value).toBe('1,189.06');
		expect(shown('price', entries).prices?.values).toEqual([1.799, 1.839]);
	});

	it('say since when, and have no line below two prices', () => {
		const since = classicTiles({
			...summary,
			averages: { ...summary.averages, from: '2026-09-03', full_period: false },
			recent_prices: summary.recent_prices.slice(1)
		});
		expect(shown('consumption', since).note).toBe(m.home_period_since({ month: 'September 2026' }));
		expect(since.price?.state).toBe('too_little');
		expect(shown('price', since).prices).toBeUndefined();
	});
});
