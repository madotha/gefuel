import { halt, move } from './move.ts';
import { feel } from './values.ts';

/**
 * Attach to a line of a chart (with `pathLength="1"`): it draws itself once, when it is first there. New numbers in the
 * same line do not start it again.
 */
export function drawIn(line: SVGElement): () => void {
	const frames = [
		{ strokeDasharray: '1', strokeDashoffset: '1' },
		{ strokeDasharray: '1', strokeDashoffset: '0' }
	];
	void move(line, frames, feel('draw'));
	return () => halt(line);
}

/** The same for what belongs to the line: it fades in. */
export function fadeIn(part: SVGElement): () => void {
	void move(part, [{ opacity: 0 }, { opacity: 1 }], feel('draw'));
	return () => halt(part);
}
