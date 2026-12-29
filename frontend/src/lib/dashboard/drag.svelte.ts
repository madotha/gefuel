import type { TileId } from '#lib/api/client.ts';
import { placeAfter, type Box } from './arrange.ts';

interface Held {
	tile: TileId;
	/** Its place, from 0, and the one it would get now. */
	from: number;
	to: number;
	/** How far it is from its place, in pixels. */
	by: number;
	/** How far the rows between move to make room. */
	height: number;
}

/** So near the edge of the window a held row moves the page, by so many pixels a frame. */
const EDGE = 56;
const STEP = 7;

/**
 * A row of the list taken at its handle with a mouse. Until it is dropped rows only look moved (transforms), so the
 * page keeps its layout. Escape, a context menu, a lost pointer and a window that loses the focus give up. A finger or a pen on the handle
 * scrolls the page; they have the buttons.
 */
export class RowDrag {
	held = $state.raw<Held | null>(null);
	#end: (() => void) | null = null;

	constructor(
		private readonly rows: () => HTMLElement | undefined,
		private readonly drop: (tile: TileId, to: number) => void
	) {}

	take(event: PointerEvent, tile: TileId): void {
		const list = this.rows();
		if (this.held || !list || event.pointerType !== 'mouse') return;
		// With Ctrl a Mac opens the context menu, although it is the main button.
		if (event.button !== 0 || event.ctrlKey) return;
		const all = [...list.children] as HTMLElement[];
		const from = all.findIndex((row) => row.dataset.tile === tile);
		if (from < 0) return;
		const handle = event.currentTarget as HTMLElement;
		handle.setPointerCapture(event.pointerId);

		const listTop = () => list.getBoundingClientRect().top;
		const boxes: Box[] = all.map((row) => {
			const { top, height } = row.getBoundingClientRect();
			return { top: top - listTop(), height };
		});
		const { top, height } = boxes[from];
		const last = boxes[boxes.length - 1];
		const start = event.clientY - listTop();
		let y = event.clientY;
		/** By the list, not by the window: it also holds while the page scrolls. */
		const follow = () => {
			const wanted = y - listTop() - start;
			const by = Math.min(Math.max(wanted, -top), last.top + last.height - top - height);
			this.held = { tile, from, to: placeAfter(boxes, from, by), by, height };
		};
		follow();

		let frame = requestAnimationFrame(function scroll() {
			const { top, bottom } = list.getBoundingClientRect();
			if (y < EDGE && top < EDGE) window.scrollBy(0, -STEP);
			else if (y > innerHeight - EDGE && bottom > innerHeight - EDGE) window.scrollBy(0, STEP);
			frame = requestAnimationFrame(scroll);
		});
		const listening = new AbortController();
		const { signal } = listening;
		this.#end = () => {
			this.#end = null;
			cancelAnimationFrame(frame);
			listening.abort();
			if (handle.hasPointerCapture(event.pointerId)) handle.releasePointerCapture(event.pointerId);
			this.held = null;
		};
		handle.addEventListener(
			'pointermove',
			(moved) => {
				// Let go where nobody told, such as on a menu.
				if ((moved.buttons & 1) === 0) {
					this.giveUp();
					return;
				}
				y = moved.clientY;
				follow();
			},
			{ signal }
		);
		handle.addEventListener(
			'pointerup',
			() => {
				const to = this.held?.to ?? from;
				this.giveUp();
				if (to !== from) this.drop(tile, to);
			},
			{ signal }
		);
		const giveUp = () => this.giveUp();
		handle.addEventListener('pointercancel', giveUp, { signal });
		handle.addEventListener('lostpointercapture', giveUp, { signal });
		window.addEventListener('blur', giveUp, { signal });
		window.addEventListener('contextmenu', giveUp, { signal, capture: true });
		window.addEventListener('scroll', follow, { signal, capture: true, passive: true });
		window.addEventListener(
			'keydown',
			(pressed) => {
				if (pressed.key !== 'Escape') return;
				// Only for the row: what is open beside it stays.
				pressed.preventDefault();
				pressed.stopPropagation();
				giveUp();
			},
			{ signal, capture: true }
		);
	}

	/** Everything stands where it stood. */
	giveUp(): void {
		this.#end?.();
	}

	/** How far the row in this place looks moved, for its `transform`. */
	shift(index: number): string | undefined {
		if (!this.held) return undefined;
		const { from, to, by, height } = this.held;
		if (index === from) return `translateY(${by}px)`;
		if (index > from && index <= to) return `translateY(${-height}px)`;
		if (index < from && index >= to) return `translateY(${height}px)`;
		return undefined;
	}
}
