export interface Point {
	x: number;
	y: number;
}

/**
 * The points of a small line chart in a box of `width` x `height`, oldest value first, the
 * highest value at the top. Drawing only: the values are plain numbers here.
 */
export function sparkline(values: number[], width: number, height: number, pad: number): Point[] {
	const low = Math.min(...values);
	const span = Math.max(...values) - low;
	return values.map((value, index) => ({
		x: values.length === 1 ? width / 2 : pad + (index * (width - 2 * pad)) / (values.length - 1),
		// All values equal: a line through the middle.
		y: span === 0 ? height / 2 : pad + (1 - (value - low) / span) * (height - 2 * pad)
	}));
}
