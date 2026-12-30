import { describe, expect, it } from 'vitest';
import { labelled, nearest, sparkline } from './sparkline.ts';

describe('sparkline', () => {
	it('spreads the values over the width, the highest at the top', () => {
		expect(sparkline([1, 3, 2], 100, 50, 5)).toEqual([
			{ x: 5, y: 45 },
			{ x: 50, y: 5 },
			{ x: 95, y: 25 }
		]);
	});

	it('draws equal values and a single value through the middle', () => {
		expect(sparkline([2, 2], 100, 50, 5).map((point) => point.y)).toEqual([25, 25]);
		expect(sparkline([2], 100, 50, 5)).toEqual([{ x: 50, y: 25 }]);
	});

	it('has no points without values', () => {
		expect(sparkline([], 100, 50, 5)).toEqual([]);
	});
});

describe('labelled', () => {
	const drawn = (values: number[]) => {
		const { points, below } = labelled(values, 100, 60, 5, 10);
		return [below, ...points.map(({ y }) => y)];
	};

	it('keeps room below after a fall, and above after a rise', () => {
		expect(drawn([1, 3, 1])).toEqual([true, 45, 5, 45]);
		expect(drawn([3, 1, 3])).toEqual([false, 15, 55, 15]);
	});

	it('writes above when nothing changed, and with one point or none', () => {
		expect(drawn([2, 2])).toEqual([false, 35, 35]);
		expect(drawn([2])).toEqual([false, 35]);
		expect(drawn([])).toEqual([false]);
	});
});

describe('nearest', () => {
	it('finds the closest point, also beyond both ends', () => {
		const places = [0.1, 0.5, 0.9];
		expect([-1, 0.1, 0.29, 0.31, 0.69, 0.71, 2].map((at) => nearest(places, at))).toEqual([
			0, 0, 0, 1, 1, 2, 2
		]);
		expect(nearest([0, 1], 0.5)).toBe(1);
		expect(nearest([0.5], 0)).toBe(0);
	});
});
