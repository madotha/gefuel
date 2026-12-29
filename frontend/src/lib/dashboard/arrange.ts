import type { TileId } from '#lib/api/client.ts';
import { MOST_TILES } from './board.ts';

/** The ways to change the list of tiles on the overview. Each gives a new list; a change that is none gives the same one back. */

export type Way = 'up' | 'down';

/** One step up or down; at the ends nothing moves. */
export function move(list: readonly TileId[], id: TileId, way: Way): TileId[] {
	const at = list.indexOf(id);
	const to = way === 'up' ? at - 1 : at + 1;
	if (at < 0 || to < 0 || to >= list.length) return [...list];
	const next = [...list];
	[next[at], next[to]] = [next[to], next[at]];
	return next;
}

export const remove = (list: readonly TileId[], id: TileId): TileId[] =>
	list.filter((tile) => tile !== id);

/** At the end, where a new tile goes; a tile that is there already, or one too many, changes nothing. */
export const add = (list: readonly TileId[], id: TileId): TileId[] =>
	list.includes(id) || list.length >= MOST_TILES ? [...list] : [...list, id];

/** From 1. */
export const placeOf = (list: readonly TileId[], id: TileId): number => list.indexOf(id) + 1;

/** Whether a button of a row can be used: not up in the first place, not down in the last. */
export const canMove = (list: readonly TileId[], id: TileId, way: Way): boolean => {
	const at = list.indexOf(id);
	return at >= 0 && (way === 'up' ? at > 0 : at < list.length - 1);
};

/**
 * Which button of the moved row keeps the focus: the one that was used, or, when it has just become unusable because the row reached an
 * end, the other one, so that the focus is never lost.
 */
export function focusAfter(list: readonly TileId[], id: TileId, way: Way): Way {
	if (canMove(list, id, way)) return way;
	return way === 'up' ? 'down' : 'up';
}
