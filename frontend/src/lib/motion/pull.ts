/** Below this many px it is a tap that was not quite still. */
const SLOP = 6;
/** Upwards there is nowhere to go: it gives a little. */
const RESIST = 6;
const GIVE = 24;
/** A finger that rested this long (ms) before it let go did not flick. */
const REST = 80;

/** One pull, from the finger's positions and times. */
export class Pull {
	#start: number;
	#base: number;
	#last: { at: number; time: number };
	#speed = 0;

	/** `base`: where the thing was when the finger took it. */
	constructor(at: number, time: number, base = 0) {
		this.#start = at;
		this.#base = base;
		this.#last = { at, time };
	}

	/** Where the thing is now. */
	to(at: number, time: number): number {
		const passed = time - this.#last.time;
		if (passed > 0) {
			this.#speed = passed > REST ? 0 : (at - this.#last.at) / passed;
			this.#last = { at, time };
		}
		const offset = this.#base + at - this.#start;
		return offset >= 0 ? offset : Math.max(-GIVE, offset / RESIST);
	}

	/** In px per ms, downwards positive. */
	speed(time: number): number {
		return time - this.#last.time > REST ? 0 : this.#speed;
	}
}

export interface Limits {
	/** Share of its size from which it closes. */
	far: number;
	/** Speed (px per ms) from which it closes, however short the way. */
	fast: number;
}

/** Let go: does it close, or spring back? A flick upwards takes a long pull back. */
export function closes(
	offset: number,
	size: number,
	speed: number,
	{ far, fast }: Limits
): boolean {
	if (offset <= 0 || speed <= -fast) return false;
	return speed >= fast || offset >= size * far;
}

export interface Pulled {
	/** Asked at the first touch. */
	enabled: () => boolean;
	/** The finger takes it: returns where it is. */
	take: () => number;
	move: (offset: number) => void;
	/** Let go; `speed` is null when the browser took the finger away. */
	release: (offset: number, speed: number | null) => void;
}

/** Pulling down at `handle`, which needs `touch-action: none`. Taps on buttons in it stay taps. Returns what ends it. */
export function pullable(handle: HTMLElement, pulled: Pulled): () => void {
	let stop: (() => void) | null = null;

	function down(event: PointerEvent) {
		if (stop || !event.isPrimary || event.button !== 0 || !pulled.enabled()) return;
		const id = event.pointerId;
		const start = event.clientY;
		let pull: Pull | null = null;
		let offset = 0;

		const moved = (next: PointerEvent) => {
			if (next.pointerId !== id) return;
			if (!pull) {
				if (Math.abs(next.clientY - start) < SLOP) return;
				pull = new Pull(start, event.timeStamp, pulled.take());
			}
			offset = pull.to(next.clientY, next.timeStamp);
			pulled.move(offset);
		};
		const ended = (last: PointerEvent) => {
			if (last.pointerId !== id) return;
			stop?.();
			if (!pull) return;
			// The click that follows is the end of the pull, not a tap on what is under the finger.
			const swallow = (click: MouseEvent) => {
				click.preventDefault();
				click.stopPropagation();
			};
			addEventListener('click', swallow, { capture: true, once: true });
			setTimeout(() => removeEventListener('click', swallow, { capture: true }));
			pulled.release(offset, last.type === 'pointercancel' ? null : pull.speed(last.timeStamp));
		};
		addEventListener('pointermove', moved);
		addEventListener('pointerup', ended);
		addEventListener('pointercancel', ended);
		stop = () => {
			stop = null;
			removeEventListener('pointermove', moved);
			removeEventListener('pointerup', ended);
			removeEventListener('pointercancel', ended);
		};
	}

	handle.addEventListener('pointerdown', down);
	return () => {
		stop?.();
		handle.removeEventListener('pointerdown', down);
	};
}
