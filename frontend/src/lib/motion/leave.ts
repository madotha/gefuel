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

/** Not in a copy: other dialogs, what would load or play again, secrets, and what lives on (the app's message). */
const NOT_COPIED =
	'dialog, iframe, object, embed, video, audio, script, input[type="password"], input[type="file"], [data-lives-on]';

/** What a picture takes from its place and its styles, which may only name an `img`. */
const PLACED = [
	'display',
	'position',
	'inset',
	'margin',
	'flex',
	'max-width',
	'max-height',
	'object-fit',
	'object-position',
	'border-radius',
	'transform',
	'visibility'
];

/** A copied picture may be asked of the server again. So it is painted; out of the page, the picture itself is free to go. */
function pictureOf(image: HTMLImageElement): Element {
	if (!image.isConnected) return image;
	const canvas = document.createElement('canvas');
	const { offsetWidth: width, offsetHeight: height, naturalWidth, naturalHeight } = image;
	const styles = getComputedStyle(image);
	for (const name of PLACED) canvas.style.setProperty(name, styles.getPropertyValue(name));
	canvas.style.width = `${width}px`;
	canvas.style.height = `${height}px`;
	if (!image.complete || !naturalWidth || !width || !height) return canvas;
	// Not larger than it shows.
	const scale = Math.min(
		1,
		Math.max(width / naturalWidth, height / naturalHeight) * devicePixelRatio
	);
	canvas.width = Math.max(1, Math.round(naturalWidth * scale));
	canvas.height = Math.max(1, Math.round(naturalHeight * scale));
	canvas.getContext('2d')?.drawImage(image, 0, 0, canvas.width, canvas.height);
	return canvas;
}

function copyOf(source: HTMLElement): { copy: HTMLElement; scrolled: [Element, number, number][] } {
	// In a document of its own nothing loads, so nothing is asked of the server before it is taken out below.
	const copy = document.implementation.createHTMLDocument('').importNode(source, true);
	const chosen = copy.querySelectorAll('select');
	source.querySelectorAll('select').forEach((select, at) => {
		const other = chosen[at];
		if (other) other.selectedIndex = select.selectedIndex;
	});
	const copies = [copy, ...copy.querySelectorAll('*')];
	const scrolled: [Element, number, number][] = [];
	[source, ...source.querySelectorAll('*')].forEach((element, at) => {
		const other = copies[at];
		if (!other) return;
		if (element.scrollTop || element.scrollLeft)
			scrolled.push([other, element.scrollTop, element.scrollLeft]);
		if (element instanceof HTMLImageElement) other.replaceWith(pictureOf(element));
	});
	copy.removeAttribute('open');
	copy.querySelectorAll(NOT_COPIED).forEach((element) => element.remove());
	// A name would take the choice from the radio buttons of the page, an id its labels.
	for (const element of [copy, ...copy.querySelectorAll('*')])
		for (const name of ['id', 'name', 'autofocus', 'popover', 'aria-live'])
			element.removeAttribute(name);
	return { copy, scrolled };
}

/** Call it while `source` still shows what is to be seen, before or right after it is taken out of the page. */
export function leave(source: HTMLElement, exit: Exit): void {
	const out = feel('out');
	if (!out) return;
	const { copy, scrolled } = copyOf(source);
	const layer = document.createElement('div');
	layer.inert = true;
	layer.setAttribute('aria-hidden', 'true');
	layer.dataset.leaving = exit.kind;
	layer.style.cssText =
		'position:fixed;inset:0;z-index:30;width:auto;height:auto;margin:0;padding:0;border:0;overflow:hidden;background:none;color:inherit;pointer-events:none';
	const { display } = getComputedStyle(source);
	copy.style.display = display && display !== 'none' ? display : 'block';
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
	const scroll = () => {
		for (const [element, top, left] of scrolled)
			element.scrollTo({ top, left, behavior: 'instant' });
		if (exit.scroll) (copy.querySelector('[data-scrolls]') ?? copy).scrollTop = exit.scroll;
	};
	// Above a modal dialog that stays open. An older browser shows it below.
	if (typeof layer.showPopover === 'function') {
		layer.popover = 'manual';
		try {
			layer.showPopover();
		} catch {
			// A popover on its way out (`beforetoggle`): until it is gone, the browser shows no other. Right after, before
			// anything is drawn, it does.
			queueMicrotask(() => {
				if (!layer.isConnected) return;
				try {
					layer.showPopover();
				} catch {
					layer.removeAttribute('popover');
				}
				scroll();
			});
		}
	}
	scroll();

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
