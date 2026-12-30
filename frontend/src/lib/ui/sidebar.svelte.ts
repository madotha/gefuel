import { MediaQuery } from 'svelte/reactivity';
import { innerWidth } from 'svelte/reactivity/window';
import {
	fold,
	mostOf,
	movedTo,
	RAIL,
	readSidebar,
	STANDARD,
	writeSidebar,
	type SidebarChoice
} from './sidebar.ts';

/** Until somebody chooses, it is a rail of icons below this width. */
const narrow = new MediaQuery('(max-width: 1279.98px)');

class SidebarState {
	#choice = $state.raw<SidebarChoice>(readSidebar());

	/** While its edge moves: how it was before. */
	#start: SidebarChoice | null = null;

	/** A rail of icons. */
	readonly folded = $derived(this.#choice.folded ?? narrow.current);
	readonly most = $derived.by(() => {
		// Larger text makes everything wider.
		const scale = parseFloat(getComputedStyle(document.documentElement).fontSize) / 16;
		return mostOf((innerWidth.current ?? 0) / scale);
	});
	/** The chosen width; undefined: the one of the styles. */
	readonly chosen = $derived(
		this.#choice.width === undefined ? undefined : Math.min(this.#choice.width, this.most)
	);
	/** What its edge stands at. */
	readonly width = $derived(this.folded ? RAIL : (this.chosen ?? STANDARD));

	#set(next: SidebarChoice, done: boolean) {
		this.#choice = next;
		if (done) writeSidebar(next);
	}
	move(px: number, done: boolean) {
		const now = { folded: this.folded, byWindow: narrow.current, done };
		this.#start ??= this.#choice;
		this.#set(movedTo(this.#choice, px, now, this.#start), done);
		if (done) this.#start = null;
	}
	toggle() {
		this.#set(fold(this.#choice, !this.folded, narrow.current), true);
	}
	/** The standard width; folded or not stays. */
	reset() {
		const { folded } = this.#choice;
		this.#set(folded === undefined ? {} : { folded }, true);
	}
}

export const sidebar = new SidebarState();
