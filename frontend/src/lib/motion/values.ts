/**
 * How things move is set by the app, in custom properties on :root (`--motion-...`): this folder only reads them. So another
 * app takes the folder over as it is and moves heavier, or without overshoot, with values of its own.
 */

/** One way of moving: `--motion-<name>-time` and `--motion-<name>-curve`. */
export interface Feel {
	/** In ms. */
	duration: number;
	easing: string;
}

/** Less motion is asked for: nothing moves, and every end comes at once. */
export const still = (): boolean =>
	typeof matchMedia !== 'function' || matchMedia('(prefers-reduced-motion: reduce)').matches;

/** `240ms` or `.24s`, in ms. A build may turn one into the other. */
export function milliseconds(text: string): number {
	const [, amount, unit] = /^\s*([\d.]+)(ms|s)\s*$/.exec(text) ?? [];
	return amount === undefined ? 0 : Number(amount) * (unit === 's' ? 1000 : 1);
}

const read = (name: string): string =>
	getComputedStyle(document.documentElement).getPropertyValue(`--motion-${name}`).trim();

/** Null: there is no movement. */
export function feel(name: string): Feel | null {
	if (still()) return null;
	const duration = milliseconds(read(`${name}-time`));
	return duration > 0 ? { duration, easing: read(`${name}-curve`) || 'linear' } : null;
}

export const amount = (name: string): number => Number.parseFloat(read(name)) || 0;
export const time = (name: string): number => milliseconds(read(name));
