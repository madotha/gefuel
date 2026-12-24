import { move, whereIs, type Place } from './move.ts';
import { feel } from './values.ts';

/**
 * What disappears does so at once, for the app, the keyboard and the fingers. Only a picture of it goes out: a copy that
 * nothing can reach. So no action waits for a movement, and nothing on its way out holds the focus or a tap.
 */
interface Leaving {
	kind: string;
	layer: HTMLElement;
	copy: HTMLElement;
	veil: HTMLElement | null;
}

const leaving: Leaving[] = [];

export interface Exit {
	/** What may take over from it: something new of the same kind starts where this one is (`takeOver`). */
	kind: string;
	frames: Keyframe[];
	/** Its place in the window; without one its own styles place it. */
	box?: DOMRect;
	/** What lies between it and the page, and how much of it was to be seen (0 to 1). */
	veil?: { background: string; from: number };
	/** How far it was scrolled. */
	scroll?: number;
}

function copyOf(source: HTMLElement): HTMLElement {
	const copy = source.cloneNode(true) as HTMLElement;
	const chosen = copy.querySelectorAll('select');
	source.querySelectorAll('select').forEach((select, at) => {
		const other = chosen[at];
		if (other) other.selectedIndex = select.selectedIndex;
	});
	copy.querySelectorAll('dialog').forEach((dialog) => dialog.remove());
	// A name would take the choice from the radio buttons of the page, an id its labels.
	for (const element of [copy, ...copy.querySelectorAll('*')])
		for (const name of ['id', 'name', 'open', 'autofocus']) element.removeAttribute(name);
	return copy;
}

/** Call it while `source` still shows what is to be seen, before or right after it is taken out of the page. */
export function leave(source: HTMLElement, exit: Exit): void {
	const out = feel('out');
	if (!out) return;
	const copy = copyOf(source);
	const layer = document.createElement('div');
	layer.inert = true;
	layer.setAttribute('aria-hidden', 'true');
	layer.dataset.leaving = exit.kind;
	layer.style.cssText =
		'position:fixed;inset:0;z-index:30;width:auto;height:auto;margin:0;padding:0;border:0;overflow:hidden;background:none;color:inherit;pointer-events:none';
	copy.style.display = getComputedStyle(source).display === 'flex' ? 'flex' : 'block';
	copy.style.position = 'absolute';
	copy.style.inset = '0';
	copy.style.pointerEvents = 'none';
	copy.style.transform = '';
	if (exit.box) {
		const { left, top, width, height } = exit.box;
		copy.style.inset = `${top}px auto auto ${left}px`;
		copy.style.width = `${width}px`;
		copy.style.height = `${height}px`;
	}
	let veil: HTMLElement | null = null;
	if (exit.veil) {
		veil = document.createElement('div');
		veil.style.cssText = 'position:absolute;inset:0';
		veil.style.background = exit.veil.background;
		layer.append(veil);
	}
	layer.append(copy);
	document.body.append(layer);
	// Above a modal dialog that stays open. An older browser shows it below.
	if (typeof layer.showPopover === 'function') {
		layer.popover = 'manual';
		layer.showPopover();
	}
	if (exit.scroll) copy.scrollTop = exit.scroll;

	const entry = { kind: exit.kind, layer, copy, veil };
	leaving.push(entry);
	if (veil) void move(veil, [{ opacity: exit.veil?.from ?? 1 }, { opacity: 0 }], out);
	void move(copy, exit.frames, out).then(() => drop(entry));
}

function drop(entry: Leaving): void {
	const at = leaving.indexOf(entry);
	if (at !== -1) leaving.splice(at, 1);
	entry.layer.remove();
}

/** Something of this kind appears again: where the last one is on its way out, which ends here. Null: there is none. */
export function takeOver(
	kind: string
): (Place & { width: number; height: number; veil: number }) | null {
	const same = leaving.filter((entry) => entry.kind === kind);
	const last = same.at(-1);
	if (!last) return null;
	const { copy, veil } = last;
	const place = {
		...whereIs(copy),
		width: copy.offsetWidth,
		height: copy.offsetHeight,
		veil: veil ? whereIs(veil).opacity : 0
	};
	same.forEach(drop);
	return place;
}

/** A message comes in: it rises a little and fades in. */
export function comeIn(element: HTMLElement, kind: string): void {
	const last = takeOver(kind);
	const from = last
		? { transform: `translateY(${last.y}px)`, opacity: last.opacity }
		: { transform: 'translateY(var(--motion-rise))', opacity: 0 };
	void move(element, [from, { transform: 'none', opacity: 1 }], feel('in'));
}

/** And goes the same way. */
export function goOut(element: HTMLElement, kind: string): void {
	const { y, opacity } = whereIs(element);
	const box = element.getBoundingClientRect();
	leave(element, {
		kind,
		box: new DOMRect(box.x, box.y - y, box.width, box.height),
		scroll: element.scrollTop,
		frames: [
			{ transform: `translateY(${y}px)`, opacity },
			{ transform: 'translateY(var(--motion-rise))', opacity: 0 }
		]
	});
}
