import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

/**
 * Contrast of the design tokens in app.css, light and dark. axe checks the rendered pages but cannot judge text over
 * glass or gradients; here every text and surface pair is computed from the tokens, against the worst case: glass
 * over black in light mode and over white in dark mode, cards over the darkest (lightest) point of the wash.
 */
const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8').replace(
	/\/\*[\s\S]*?\*\//g,
	''
);

type Rgba = [r: number, g: number, b: number, a: number]; // channels 0..1

/** The custom properties of the first block of `selector` (default `:root`) after `from`. */
function tokensAfter(from: string, selector = ':root'): Record<string, string> {
	const start = css.indexOf(`${selector} {`, css.indexOf(from));
	const block = css.slice(css.indexOf('{', start) + 1, css.indexOf('}', start));
	return Object.fromEntries(
		[...block.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].replace(/\s+/g, ' ')])
	);
}

const light = { ...tokensAfter(':root {'), ...tokensAfter('@supports (color: oklch') };
const darkSelector = ":root[data-theme='dark']";
const darkOnly = tokensAfter(darkSelector, darkSelector);
const dark = { ...light, ...darkOnly };

/** Splits at commas outside parentheses. */
function split(text: string): string[] {
	const parts = [''];
	let depth = 0;
	for (const char of text) {
		if (char === '(') depth += 1;
		if (char === ')') depth -= 1;
		if (char === ',' && depth === 0) parts.push('');
		else parts[parts.length - 1] += char;
	}
	return parts.map((part) => part.trim());
}

const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const gamma = (c: number) =>
	Math.min(1, Math.max(0, c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055));

/** Turns the hue in OKLCH. */
function turn([r8, g8, b8, a]: Rgba, degrees: number): Rgba {
	const [r, g, b] = [linear(r8), linear(g8), linear(b8)];
	const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
	const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
	const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
	const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
	const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
	const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
	const hue = Math.atan2(B, A) + (degrees * Math.PI) / 180;
	const chroma = Math.hypot(A, B);
	const [a2, b2] = [chroma * Math.cos(hue), chroma * Math.sin(hue)];
	const l3 = (L + 0.3963377774 * a2 + 0.2158037573 * b2) ** 3;
	const m3 = (L - 0.1055613458 * a2 - 0.0638541728 * b2) ** 3;
	const s3 = (L - 0.0894841775 * a2 - 1.291485548 * b2) ** 3;
	return [
		gamma(4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3),
		gamma(-1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3),
		gamma(-0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3),
		a
	];
}

/** A colour as app.css writes them: hex, rgb(), var(), color-mix(in srgb, …), oklch(from …). */
function colour(text: string, tokens: Record<string, string>): Rgba {
	const value = text.trim();
	if (value === 'black') return [0, 0, 0, 1];
	if (value === 'white') return [1, 1, 1, 1];
	if (value === 'transparent') return [0, 0, 0, 0];
	if (value.startsWith('#')) {
		const channel = (at: number) => parseInt(value.slice(at, at + 2), 16) / 255;
		return [channel(1), channel(3), channel(5), 1];
	}
	const inner = value.slice(value.indexOf('(') + 1, -1);
	if (value.startsWith('var(')) {
		if (!(inner in tokens)) throw new Error(`unknown token ${inner}`);
		return colour(tokens[inner], tokens);
	}
	if (value.startsWith('rgb(')) {
		const [r, g, b, a = 1] = inner.split(/[\s/]+/).map(Number);
		return [r / 255, g / 255, b / 255, a];
	}
	if (value.startsWith('oklch(from ')) {
		const [, base, degrees] = /^from (.+) l c calc\(h \+ (\d+)\)$/.exec(inner) ?? [];
		return turn(colour(base, tokens), Number(degrees));
	}
	if (value.startsWith('color-mix(in srgb,')) {
		const [, first, second] = split(inner);
		const [, name, percent] = /^(.*) ([\d.]+)%$/.exec(first) ?? [];
		const share = Number(percent) / 100;
		const [x, y] = [colour(name, tokens), colour(second, tokens)];
		const alpha = x[3] * share + y[3] * (1 - share);
		// Premultiplied, as CSS mixes.
		const mixed = [0, 1, 2].map(
			(i) => (x[i] * x[3] * share + y[i] * y[3] * (1 - share)) / (alpha || 1)
		);
		return [mixed[0], mixed[1], mixed[2], alpha];
	}
	throw new Error(`cannot read the colour ${value}`);
}

const over = (top: Rgba, below: Rgba): Rgba => {
	const mix = (i: number) => top[i] * top[3] + below[i] * (1 - top[3]);
	return [mix(0), mix(1), mix(2), 1];
};
const luminance = ([r, g, b]: Rgba) => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
function contrast(x: Rgba, y: Rgba): number {
	const [low, high] = [luminance(x), luminance(y)].sort((p, q) => p - q);
	return (high + 0.05) / (low + 0.05);
}

const black: Rgba = [0, 0, 0, 1];
const white: Rgba = [1, 1, 1, 1];

/** Every pair: text, surface, contrast, minimum. */
function pairs(tokens: Record<string, string>, isDark: boolean) {
	const c = (name: string) => colour(`var(--${name})`, tokens);
	const behind = isDark ? white : black;
	const wash = over(c('wash-2'), over(c('wash-1'), c('bg')));
	const card = over(c('card'), wash);
	const bar = over(c('glass-bar'), behind);
	const tab = over(c('tab-active'), bar);
	// The scrim lies between the page and the sheet.
	const sheet = over(c('glass-sheet'), isDark ? over(c('scrim'), white) : black);
	const sheetCard = over(c('card-sheet'), sheet);
	const [footerTop, footerBottom] = split(
		tokens['--glass-footer'].slice('linear-gradient('.length, -1)
	)
		.slice(1)
		.map((stop) => over(colour(stop, tokens), white));
	const heroSheen = over(c('hero-sheen'), c('hero-from'));
	// The plate badge is seen by its white rim or by the dark line inside it, whichever differs more from what is
	// below it.
	const plateEdge = (surface: Rgba) =>
		contrast(c('plate-bg'), surface) > contrast(c('plate-text'), surface)
			? c('plate-bg')
			: c('plate-text');

	const AA = 4.5;
	const AAA = 7;
	const AAALarge = 4.5; // from 24 px, or 18.7 px bold
	const shape = 3; // borders, switches, focus rings
	const list: [string, Rgba, Rgba, number][] = [
		// Page and cards
		['text on the wash', c('text'), wash, AAA],
		['secondary text on the wash', c('text-secondary'), wash, AA],
		['accent text on the wash', c('accent-text'), wash, AA],
		['error on a card', c('danger'), card, AA],
		['button that deletes', c('danger'), c('surface'), AA],
		['key number on a card', c('text'), card, AAA],
		['secondary text on a card', c('text-secondary'), card, AA],
		['accent text on a card', c('accent-text'), card, AA],
		['accent text on a tint', c('accent-text'), c('tint'), AA],
		['text on a pressed row', c('text'), c('tint'), AA],
		['secondary text on a pressed row', c('text-secondary'), c('tint'), AA],
		['warning', c('warning-text'), c('warning-bg'), AA],
		['text in a field', c('text'), c('field-bg'), AAA],
		['error in a field', c('danger'), c('field-bg'), AA],
		['segment, chosen', c('text'), c('control-thumb'), AA],
		['segment, not chosen', c('text'), c('control-track'), AA],
		// Glass
		['tab', c('on-glass'), bar, AA],
		['active tab', c('accent-text'), tab, AA],
		['small title in the bar', c('text'), bar, AA],
		['tab, solid bar', c('on-glass'), c('glass-bar-solid'), AA],
		['sheet title', c('text'), sheet, AAA],
		['sheet link', c('accent-text-glass'), sheet, AA],
		['sheet card, name', c('text'), sheetCard, AA],
		['sheet card, detail', c('text-secondary'), sheetCard, AA],
		['sheet card, link', c('accent-text'), sheetCard, AA],
		['sheet link, solid sheet', c('accent-text-glass'), c('glass-sheet-solid'), AA],
		['sheet text next to controls', c('on-glass'), sheet, AA],
		['sheet card, link that deletes', c('danger'), sheetCard, AA],
		['owner pill', c('on-accent'), c('accent-text'), AA],
		// Accent surfaces
		['hero number', c('on-hero'), c('hero-from'), AAA],
		['hero number at the end of the gradient', c('on-hero'), c('hero-to'), AAA],
		['hero text in the sheen', c('on-hero'), heroSheen, AA],
		['large hero number in the sheen', c('on-hero'), heroSheen, AAALarge],
		['hero, secondary text', c('on-hero-secondary'), c('hero-from'), AA],
		['footer number', c('on-hero'), footerTop, AAA],
		['footer number, below', c('on-hero'), footerBottom, AAA],
		['footer, secondary text', c('on-hero-secondary'), footerTop, AA],
		['white button', c('on-hero-button'), white, AAA],
		['filled button, top', c('on-accent'), c('button-from'), AA],
		['filled button, bottom', c('on-accent'), c('action-to'), AA],
		// Shapes
		['plus on the add button, top', c('on-accent'), c('action-from'), shape],
		['plus on the add button, bottom', c('on-accent'), c('action-to'), shape],
		['border of a field on a card', c('field-border'), card, shape],
		['border of a field on the field', c('field-border'), c('field-bg'), shape],
		['switch, off', c('switch-off'), card, shape],
		['switch, on', c('accent'), card, shape],
		['switch thumb, off', white, c('switch-off'), shape],
		['border of an outlined pill', c('outline'), card, shape],
		['focus ring on the wash', c('focus'), wash, shape],
		['focus ring on a card', c('focus'), card, shape],
		['line of the sparkline', c('accent'), card, shape],
		// Vehicles: the icon on its square, the plate badge on everything it stands on
		['vehicle icon on its square', c('accent-text'), c('tint'), shape],
		['vehicle icon on its square, chosen', c('on-hero'), over(c('hero-slot'), c('hero-from')), AA],
		[
			'vehicle icon on its square, in the sheen',
			c('on-hero'),
			over(c('hero-slot'), heroSheen),
			shape
		],
		['plate', c('plate-text'), c('plate-bg'), AAA],
		['line of the plate', c('plate-text'), c('plate-bg'), shape],
		...(
			[
				['a card', card],
				['a pressed row', c('tint')],
				['a card of the sheet', sheetCard],
				['the accent surface', c('hero-from')],
				['the accent surface, end of the gradient', c('hero-to')],
				['the accent surface, sheen', heroSheen]
			] as [string, Rgba][]
		).map(([name, surface]): [string, Rgba, Rgba, number] => [
			`plate against ${name}`,
			plateEdge(surface),
			surface,
			shape
		]),
		['more plates, on the accent surface', c('on-hero-secondary'), c('hero-from'), AA]
	];
	return list.map(([name, text, surface, minimum]) => ({
		name,
		ratio: contrast(text, surface),
		minimum
	}));
}

describe.each([
	['light', light, false],
	['dark', dark, true]
] as const)('contrast of the tokens, %s', (_mode, tokens, isDark) => {
	it.each(pairs(tokens, isDark))('$name: at least $minimum:1', ({ ratio, minimum }) => {
		expect(ratio).toBeGreaterThanOrEqual(minimum);
	});
});

describe('the theme', () => {
	it('is picked by data-theme on <html> alone: no media query repeats the dark values', () => {
		expect(css).not.toContain('prefers-color-scheme');
		expect(Object.keys(darkOnly).length).toBeGreaterThan(30);
	});

	it('overrides only tokens the light block defines', () => {
		for (const name of Object.keys(darkOnly)) expect(light, name).toHaveProperty([name]);
	});

	it('tells the browser the scheme, so native controls, pickers and scrollbars follow', () => {
		expect(css).toMatch(/:root \{\s*(?:\/\*[^*]*\*\/\s*)?color-scheme: light;/);
		expect(css).toMatch(/:root\[data-theme='dark'\] \{\s*color-scheme: dark;/);
	});

	it('keeps reduced transparency stronger than the dark block', () => {
		expect(css).toMatch(
			/prefers-reduced-transparency: reduce\) \{\s*(?:\/\*[^*]*\*\/\s*)?:root:root \{/
		);
	});
});

describe('the finish', () => {
	it('derives every teal from the accent: no other colour near its hue is written out', () => {
		const written = [...css.matchAll(/#[0-9a-f]{6}\b/gi)].map((match) => match[0].toLowerCase());
		const teal = written.filter((hex) => {
			const [r, g, b] = colour(hex, {});
			return Math.min(g, b) - r > 0.1;
		});
		expect(teal.sort()).toEqual(['#007a7a', '#3fd0cb']);
	});

	it('uses the same blur in both notations, written out for older Safari versions', () => {
		const rule = /\.glass \{([^}]*)\}/.exec(css)?.[1] ?? '';
		const blurs = [...rule.matchAll(/backdrop-filter: ([^;]+);/g)].map((match) => match[1]);
		expect(blurs).toHaveLength(2);
		expect(blurs[0]).toBe(blurs[1]);
		expect(blurs[0]).toMatch(/^blur\(/);
	});
});
