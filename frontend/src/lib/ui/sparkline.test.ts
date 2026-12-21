import { describe, expect, it } from 'vitest';
import { sparkline } from './sparkline.ts';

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
