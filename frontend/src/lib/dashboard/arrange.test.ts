import { describe, expect, it } from 'vitest';
import type { TileId } from '#lib/api/client.ts';
import { MOST_TILES, tileIds } from './board.ts';
import { add, canMove, focusAfter, move, moveTo, placeAfter, placeOf, remove } from './arrange.ts';

const list: TileId[] = ['consumption', 'price', 'since_last'];

describe('arrange', () => {
	it('moves a tile one place, and only inside the list', () => {
		expect(move(list, 'price', 'up')).toEqual(['price', 'consumption', 'since_last']);
		expect(move(list, 'price', 'down')).toEqual(['consumption', 'since_last', 'price']);
		expect(move(list, 'consumption', 'up')).toEqual(list);
		expect(move(list, 'since_last', 'down')).toEqual(list);
		expect(move(list, 'per_tank', 'down')).toEqual(list);
	});

	it('never changes the list it was given', () => {
		const before = [...list];
		move(list, 'price', 'up');
		remove(list, 'price');
		add(list, 'per_tank');
		expect(list).toEqual(before);
	});

	it('removes a tile and adds one at the end, each once', () => {
		expect(remove(list, 'price')).toEqual(['consumption', 'since_last']);
		expect(remove(list, 'per_tank')).toEqual(list);
		expect(add(list, 'per_tank')).toEqual([...list, 'per_tank']);
		expect(add(list, 'price')).toEqual(list);
	});

	it('does not hold more tiles than the server keeps', () => {
		expect(tileIds.length).toBeLessThanOrEqual(MOST_TILES);
		const full = Array.from({ length: MOST_TILES }, (_, at) => `x${at}` as TileId);
		expect(add(full, 'price')).toEqual(full);
	});

	it('counts places from 1 and says which buttons can be used', () => {
		expect(placeOf(list, 'price')).toBe(2);
		expect(placeOf(list, 'per_tank')).toBe(0);
		expect(canMove(list, 'consumption', 'up')).toBe(false);
		expect(canMove(list, 'consumption', 'down')).toBe(true);
		expect(canMove(list, 'since_last', 'down')).toBe(false);
		expect(canMove(['price'], 'price', 'up')).toBe(false);
	});

	it('keeps the focus on the button that was used, or on the other one when it ends', () => {
		expect(focusAfter(move(list, 'since_last', 'up'), 'since_last', 'up')).toBe('up');
		expect(focusAfter(move(list, 'price', 'up'), 'price', 'up')).toBe('down');
		expect(focusAfter(move(list, 'price', 'down'), 'price', 'down')).toBe('up');
	});
});

describe('a row that is dragged', () => {
	it('goes to its new place, and the others keep their order', () => {
		expect(moveTo(list, 'consumption', 2)).toEqual(['price', 'since_last', 'consumption']);
		expect(moveTo(list, 'since_last', 0)).toEqual(['since_last', 'consumption', 'price']);
		expect(moveTo(list, 'price', 1)).toEqual(list);
		expect(moveTo(list, 'per_tank', 0)).toEqual(list);
	});

	// Rows of 50, 100 (a name on two lines) and 50 pixels.
	const boxes = [
		{ top: 0, height: 50 },
		{ top: 50, height: 100 },
		{ top: 150, height: 50 }
	];
	it.each([
		[0, 0, 0],
		[0, 50, 0],
		[0, 51, 1],
		[0, 126, 2],
		[2, -50, 2],
		[2, -51, 1],
		[2, -126, 0],
		[1, 26, 2],
		[1, -26, 0],
		[1, 25, 1]
	])('from place %i by %i pixels gets place %i', (from, by, to) => {
		expect(placeAfter(boxes, from, by)).toBe(to);
	});
});
