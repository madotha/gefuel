import type { Me, SummaryTiles, TileId } from '#lib/api/client.ts';

/**
 * The tiles of the overview below the last stop: which there are, which the person chose, and which of them a vehicle shows. The server
 * knows the same IDs; a tile it does not know is left out of its answer, and an ID it sends that this app does not know is dropped here.
 */

/** Every tile this app knows, in the order of the list "More tiles". */
export const tileIds: readonly TileId[] = [
	'consumption',
	'fuel_per_100',
	'since_last',
	'last_30_days',
	'price',
	'fuel_month',
	'per_tank',
	'year_compare',
	'costs_year',
	'cost_per_km',
	'distance',
	'savings',
	'stations'
];

/** What stands on the overview of everybody who chose nothing: the tiles of 0.16.0, in their order. */
export const standardTiles: readonly TileId[] = tileIds.slice(0, 5);

/** The two tiles about all costs: on the standard they come after the others once the vehicle has a cost besides fuel. */
export const costTiles: readonly TileId[] = ['costs_year', 'cost_per_km'];

/** The whole standard. A vehicle without a cost leaves the cost tiles out, so they can stand in every list without harm. */
export const fullStandard: readonly TileId[] = [...standardTiles, ...costTiles];

/** The most the server keeps. */
export const MOST_TILES = 16;

/** The wide ones take the width of two small ones. */
export const wideTiles: readonly TileId[] = ['price', 'fuel_month', 'stations'];
export const isWide = (id: TileId): boolean => wideTiles.includes(id);

export const isTileId = (id: unknown): id is TileId => tileIds.includes(id as TileId);

/** What has a choice of tiles: the account for all vehicles, and a vehicle that has its own. */
export type BoardHolder = { board?: Me['board'] | null } | null | undefined;

/** Whether the server has tiles at all: up to 0.16.0 it neither sends `board` nor takes `tiles` in the summary. */
export const hasBoard = (me: BoardHolder): boolean => me?.board !== undefined && me.board !== null;

/**
 * What the person chose, each tile once and only those that are known; `null`: nothing, the standard counts. So it does when this app knows
 * none of the chosen ones (a later release made them), as on the server; only a list that was emptied on purpose is empty.
 */
export function chosenTiles(me: BoardHolder): TileId[] | null {
	const tiles = me?.board?.tiles;
	if (!Array.isArray(tiles)) return null;
	const known = tiles.filter((id, at) => isTileId(id) && tiles.indexOf(id) === at);
	return known.length === 0 && tiles.length > 0 ? null : known;
}

/** Whether the server keeps a list of its own for a vehicle: up to 0.17.0 a vehicle has no `board`, not even an empty one. */
export const keepsOwn = (vehicle: BoardHolder): boolean => vehicle?.board !== undefined;

/** Whose list counts for a vehicle: its own, else the one of the account. All functions below take it. */
export const boardOf = (me: BoardHolder, vehicle: BoardHolder): BoardHolder =>
	hasBoard(me) && chosenTiles(vehicle) !== null ? vehicle : me;

/** The tiles a person sees on the overview of a vehicle that has all of them, the start of every change: the choice, or the whole standard. */
export const tilesOf = (me: BoardHolder): TileId[] => chosenTiles(me) ?? [...fullStandard];

/** What stands there before the answer is known: on the standard without the cost tiles, which not every vehicle has. */
export const tilesAhead = (me: BoardHolder): TileId[] => chosenTiles(me) ?? [...standardTiles];

/** The IDs the summary is asked for. `null`: ask nothing (an older server, or nothing is chosen). */
export function tilesToAsk(me: BoardHolder): TileId[] | null {
	if (!hasBoard(me)) return null;
	const chosen = chosenTiles(me);
	if (chosen === null) return [...fullStandard];
	return chosen.length === 0 ? null : chosen;
}

/**
 * The tiles of one vehicle, in their order. A tile the answer has no entry for is not shown, nor is one that is not possible for this
 * vehicle. On the standard a price without a line is left out, too, as it was before the tiles were chosen. `classic`: the entries were
 * made from the older fields of the summary (an older server, an older copy), which know the standard tiles only.
 */
export function boardFor(me: BoardHolder, answer: SummaryTiles, classic = false): TileId[] {
	const chosen = classic ? null : chosenTiles(me);
	const ids = chosen ?? fullStandard;
	return ids.filter((id) => {
		const entry = answer[id];
		if (entry === undefined || entry.state === 'not_possible') return false;
		return !(chosen === null && id === 'price' && entry.state !== 'ok');
	});
}

/** The tiles that are not on the board, in the order of the list. */
export const otherTiles = (ids: readonly TileId[]): TileId[] =>
	tileIds.filter((id) => !ids.includes(id));

/** What a switch on a page of a statistic can show: the tiles that open the page, in the order of the list. */
export const tilesOfPage = (page: string): TileId[] => tileIds.filter((id) => opens[id] === page);

/** The page each tile opens. The costs tiles open the costs tab, which has no switch. */
export const opens: Record<
	TileId,
	| '/stats/consumption'
	| '/stats/fuel-costs'
	| '/stats/stops'
	| '/stats/price'
	| '/stats/distance'
	| '/stats/savings'
	| '/stats/stations'
	| '/costs'
> = {
	consumption: '/stats/consumption',
	fuel_per_100: '/stats/fuel-costs',
	since_last: '/stats/stops',
	last_30_days: '/stats/fuel-costs',
	price: '/stats/price',
	fuel_month: '/stats/fuel-costs',
	per_tank: '/stats/stops',
	year_compare: '/stats/fuel-costs',
	costs_year: '/costs',
	cost_per_km: '/costs',
	distance: '/stats/distance',
	savings: '/stats/savings',
	stations: '/stats/stations'
};

/**
 * Whether the numbers of the five older tiles come from the older fields of the summary: the answer has no `tiles` (an older server, an
 * older copy). Not so when nothing is chosen on purpose: then nothing was asked.
 */
export const isClassic = (me: BoardHolder, answer: SummaryTiles | undefined): boolean =>
	answer === undefined && chosenTiles(me)?.length !== 0;
