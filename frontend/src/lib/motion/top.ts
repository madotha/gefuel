import { feel } from './values.ts';

/** Back to the top of the page, with the time of something that comes in; the first touch or turn of the wheel ends it. */
export function toTop(): void {
	const from = scrollY;
	const duration = feel('in')?.duration ?? 0;
	if (duration === 0 || from <= 0) return scrollTo(0, 0);
	let frame = 0;
	let start: number | null = null;
	const end = () => {
		cancelAnimationFrame(frame);
		for (const type of ['pointerdown', 'wheel', 'keydown']) removeEventListener(type, end);
	};
	const step = (now: number) => {
		start ??= now;
		const left = Math.max(0, 1 - (now - start) / duration);
		scrollTo(0, from * left ** 3);
		if (left === 0) end();
		else frame = requestAnimationFrame(step);
	};
	for (const type of ['pointerdown', 'wheel', 'keydown'])
		addEventListener(type, end, { passive: true });
	frame = requestAnimationFrame(step);
}
