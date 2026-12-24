import { move, moving, whereIs } from './move.ts';
import { feel, still } from './values.ts';

/** Where an entry stands in the window, in px. */
export interface Spot<K> {
	/** Its place without the movement it is in. */
	top: number;
	bottom: number;
	/** How far a movement has it away from there, and how much of it is to be seen. */
	y: number;
	opacity: number;
	/** The group it belongs to; null: it is one itself. */
	group: K | null;
}

/** An entry starts `y` px from its place, with this opacity, and goes there. */
export interface Step<K> {
	key: K;
	y: number;
	opacity: number;
}

const NONE = 0.5;

/**
 * What has to move so a list that has changed does not jump: what was there before comes from where it was, what is new
 * fades in at its place. Groups come before their entries, and an entry moves within its group. Nothing moves when the
 * change lies above what is seen: there the browser keeps the place.
 */
export function stepsOf<K>(
	before: ReadonlyMap<K, Spot<K>>,
	now: ReadonlyMap<K, Spot<K>>,
	height: number
): Step<K>[] {
	const seen = ({ top, bottom }: Spot<K>) => bottom > 0 && top < height;
	const kept = [...before].find(([key, spot]) => spot.group !== null && seen(spot) && now.has(key));
	const place = kept && now.get(kept[0]);
	// Another list altogether.
	if (!kept || !place) return [];
	const above =
		[...before].some(([key, spot]) => !now.has(key) && seen(spot) && spot.top < kept[1].top) ||
		[...now].some(([key, spot]) => !before.has(key) && seen(spot) && spot.top < place.top);
	if (Math.abs(kept[1].top - place.top) >= NONE && !above) return [];

	const steps: Step<K>[] = [];
	const shifts = new Map<K, number>();
	for (const [key, spot] of now) {
		const old = before.get(key);
		const inNew = spot.group !== null && !shifts.has(spot.group);
		if (!old) {
			if (!inNew && seen(spot)) steps.push({ key, y: 0, opacity: 0 });
			continue;
		}
		const shift = old.top - spot.top;
		shifts.set(key, shift);
		const own = shift - (spot.group === null ? 0 : (shifts.get(spot.group) ?? 0));
		if (Math.abs(own) >= NONE && (seen(old) || seen(spot)))
			steps.push({ key, y: old.y + own, opacity: old.opacity });
	}
	return steps;
}

/** The groups of a list and the entries in them, as far as they are within a window's height of what is seen. */
function spotsOf(list: HTMLElement, entries: string): Map<HTMLElement, Spot<HTMLElement>> {
	const spots = new Map<HTMLElement, Spot<HTMLElement>>();
	const height = innerHeight;
	const add = (element: HTMLElement, group: HTMLElement | null, away: number) => {
		const { top, bottom } = element.getBoundingClientRect();
		if (bottom < -height || top > 2 * height) return null;
		const { y, opacity } = moving(element) ? whereIs(element) : { y: 0, opacity: 1 };
		const spot = { top: top - y - away, bottom: bottom - y - away, y, opacity, group };
		spots.set(element, spot);
		return spot;
	};
	for (const group of list.children) {
		if (!(group instanceof HTMLElement)) continue;
		const spot = add(group, null, 0);
		if (!spot) continue;
		for (const entry of group.querySelectorAll<HTMLElement>(`:scope > ${entries}`))
			add(entry, group, spot.y);
	}
	return spots;
}

/**
 * The entries of a list close the gap of one that goes and make room for one that comes. Only `transform` and `opacity`
 * move, and only what is in view, so a long list stays smooth. The list itself has changed at once: every tap counts.
 * `list` holds the groups, `entries` is the selector of the entries in them.
 */
export class Gaps {
	#before: Map<HTMLElement, Spot<HTMLElement>> | null = null;

	/** Right before the list changes. */
	before(list: HTMLElement | null | undefined, entries: string): void {
		this.#before = list && !still() ? spotsOf(list, entries) : null;
	}

	/** Right after. */
	after(list: HTMLElement | null | undefined, entries: string): void {
		const before = this.#before;
		this.#before = null;
		if (!before || before.size === 0 || !list || still()) return;
		const steps = stepsOf(before, spotsOf(list, entries), innerHeight);
		const [room, appear] = [feel('gap'), feel('in')];
		for (const { key, y, opacity } of steps) {
			if (y === 0 && opacity === 0) {
				void move(key, [{ opacity: 0 }, { opacity: 1 }], appear);
				continue;
			}
			const from = { transform: `translateY(${y}px)`, opacity };
			void move(key, [from, { transform: 'none', opacity: 1 }], room);
		}
	}
}
