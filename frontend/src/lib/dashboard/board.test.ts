import { describe, expect, it } from 'vitest';
import type { Me, SummaryTiles, TileId } from '#lib/api/client.ts';
import {
	boardFor,
	boardOf,
	chosenTiles,
	costTiles,
	hasBoard,
	isClassic,
	keepsOwn,
	isWide,
	opens,
	otherTiles,
	standardTiles,
	tileIds,
	tilesAhead,
	tilesOf,
	tilesOfPage,
	tilesToAsk,
	wideTiles
} from './board.ts';

const me = (tiles: TileId[] | null | undefined): Pick<Me, 'board'> =>
	({ board: tiles === undefined ? undefined : { tiles } }) as Pick<Me, 'board'>;
const old = {} as Pick<Me, 'board'>;

/** An entry for each tile, with a state. */
const entries = (
	states: Partial<Record<TileId, 'ok' | 'too_little' | 'not_possible' | null>> = {}
) =>
	Object.fromEntries(
		tileIds.flatMap((id) => {
			const state = states[id] === undefined ? 'ok' : states[id];
			return state === null ? [] : [[id, { state }]];
		})
	) as unknown as SummaryTiles;

describe('the standard', () => {
	it('is the five tiles of 0.16.0, in their order, the price last', () => {
		expect(standardTiles).toEqual([
			'consumption',
			'fuel_per_100',
			'since_last',
			'last_30_days',
			'price'
		]);
		// Every change starts from the whole standard, so the first one takes no cost tile away.
		expect(tilesOf(me(null))).toEqual([...standardTiles, ...costTiles]);
		expect(tilesAhead(me(null))).toEqual([...standardTiles]);
		expect(tilesAhead(me(['price']))).toEqual(['price']);
	});

	it('is what anybody sees who chose nothing, an older server included', () => {
		expect(chosenTiles(me(null))).toBeNull();
		expect(chosenTiles(old)).toBeNull();
		expect(chosenTiles(null)).toBeNull();
		expect(
			boardFor(me(null), entries({ costs_year: 'not_possible', cost_per_km: 'not_possible' }))
		).toEqual([...standardTiles]);
	});

	it('gets the two cost tiles after the others once the vehicle has a cost, and not before', () => {
		expect(boardFor(me(null), entries())).toEqual([...standardTiles, ...costTiles]);
		expect(
			boardFor(me(null), entries({ costs_year: 'not_possible', cost_per_km: 'not_possible' }))
		).toEqual([...standardTiles]);
		// With a cost, but not enough kilometres: the tile stays with a dash.
		expect(boardFor(me(null), entries({ cost_per_km: 'too_little' })).at(-1)).toBe('cost_per_km');
	});

	it('shows no price without a line, as it did before the tiles could be chosen', () => {
		expect(boardFor(me(null), entries({ price: 'too_little' }))).toEqual(
			[...standardTiles, ...costTiles].filter((id) => id !== 'price')
		);
		expect(boardFor(me(['price', 'consumption']), entries({ price: 'too_little' }))).toEqual([
			'price',
			'consumption'
		]);
	});
});

describe('a choice', () => {
	it('keeps the order and shows only what was chosen', () => {
		const chosen: TileId[] = ['price', 'fuel_month', 'consumption'];
		expect(boardFor(me(chosen), entries())).toEqual(chosen);
	});

	it('can be empty: the overview has no tile then, and nothing is asked', () => {
		expect(boardFor(me([]), entries())).toEqual([]);
		expect(tilesToAsk(me([]))).toBeNull();
		expect(isClassic(me([]), undefined)).toBe(false);
	});

	it('does not add the cost tiles by itself, or any tile that is new', () => {
		expect(boardFor(me(['consumption']), entries())).toEqual(['consumption']);
		// Neither on the standard, nor on the list a first change starts from, nor in what is asked.
		for (const list of [boardFor(me(null), entries()), tilesOf(me(null)), tilesToAsk(me(null))])
			expect(list).toEqual([...standardTiles, ...costTiles]);
	});

	it('drops what this release does not know, and what is there twice', () => {
		const stored = ['price', 'from_the_future', 'consumption', 'price'] as TileId[];
		expect(chosenTiles(me(stored))).toEqual(['price', 'consumption']);
		// Only unknown ones: the standard, as on the server, not an empty overview.
		expect(chosenTiles(me(['from_the_future'] as unknown as TileId[]))).toBeNull();
	});

	it('leaves out a tile that is not possible for this vehicle, and one the answer has no entry for', () => {
		const chosen: TileId[] = ['costs_year', 'consumption', 'per_tank', 'cost_per_km'];
		expect(
			boardFor(
				me(chosen),
				entries({ costs_year: 'not_possible', per_tank: null, cost_per_km: 'not_possible' })
			)
		).toEqual(['consumption']);
	});

	it('keeps a tile that only lacks data', () => {
		expect(boardFor(me(['per_tank', 'year_compare']), entries({ per_tank: 'too_little' }))).toEqual(
			['per_tank', 'year_compare']
		);
	});
});

describe('what is asked', () => {
	it('is the standard and the cost tiles for the standard, the choice otherwise', () => {
		expect(tilesToAsk(me(null))).toEqual([...standardTiles, ...costTiles]);
		expect(tilesToAsk(me(['price', 'per_tank']))).toEqual(['price', 'per_tank']);
	});

	it('is nothing for a server that has no board: it would refuse the parameter', () => {
		expect(hasBoard(old)).toBe(false);
		expect(tilesToAsk(old)).toBeNull();
		expect(tilesToAsk(null)).toBeNull();
	});
});

describe('the older fields', () => {
	it('count when the answer has no tiles, whatever was chosen', () => {
		expect(isClassic(old, undefined)).toBe(true);
		expect(isClassic(me(['price']), undefined)).toBe(true);
		expect(isClassic(me(['price']), {})).toBe(false);
		// Nobody sees a tile of the choice that the older fields do not have: they show the standard.
		const older = entries({ fuel_month: null, costs_year: null, cost_per_km: null });
		expect(boardFor(me(['fuel_month']), older, true)).toEqual([...standardTiles]);
	});
});

describe('sizes and pages', () => {
	it('knows three wide tiles', () => {
		expect(wideTiles).toEqual(['price', 'fuel_month', 'stations']);
		expect(tileIds.filter(isWide)).toEqual(['price', 'fuel_month', 'stations']);
	});

	it('lists what is not on the board in the order of the list', () => {
		expect(otherTiles(['price', 'consumption'])).toEqual(
			tileIds.filter((id) => id !== 'price' && id !== 'consumption')
		);
		expect(otherTiles([...tileIds])).toEqual([]);
	});

	it('has the tiles of each page for its switch, and none for the costs', () => {
		expect(tilesOfPage('/stats/consumption')).toEqual(['consumption']);
		expect(tilesOfPage('/stats/price')).toEqual(['price']);
		expect(tilesOfPage('/stats/stops')).toEqual(['since_last', 'per_tank']);
		expect(tilesOfPage('/stats/fuel-costs')).toEqual([
			'fuel_per_100',
			'last_30_days',
			'fuel_month',
			'year_compare'
		]);
		for (const id of ['distance', 'savings', 'stations'] as const)
			expect(tilesOfPage(`/stats/${id}`)).toEqual([id]);
		expect(Object.keys(opens).sort()).toEqual([...tileIds].sort());
	});
});

describe('which list counts for a vehicle', () => {
	const vehicle = (tiles: string[] | null) => ({
		board: tiles === null ? null : { tiles: tiles as TileId[] }
	});

	it('is its own, also an empty one, else the common one, else the standard', () => {
		const common = me(['price', 'stations']);
		expect(chosenTiles(boardOf(common, vehicle(['distance'])))).toEqual(['distance']);
		expect(chosenTiles(boardOf(common, vehicle([])))).toEqual([]);
		expect(chosenTiles(boardOf(common, vehicle(null)))).toEqual(['price', 'stations']);
		expect(chosenTiles(boardOf(me(null), vehicle(null)))).toBeNull();
		expect(chosenTiles(boardOf(me(null), vehicle(['distance'])))).toEqual(['distance']);
	});

	it('is the common one when this app knows no tile of the own list', () => {
		expect(chosenTiles(boardOf(me(['price']), vehicle(['from_the_future'])))).toEqual(['price']);
	});

	it('is the common one of an older server or an older copy, which say nothing of the vehicle', () => {
		expect(chosenTiles(boardOf(me(['price']), {}))).toEqual(['price']);
		expect([keepsOwn({}), keepsOwn(null), keepsOwn(vehicle(null))]).toEqual([false, false, true]);
		// A server without tiles at all is asked for none, whatever a copy of the vehicle still says.
		expect(tilesToAsk(boardOf(old, vehicle(['price'])))).toBeNull();
	});
});
