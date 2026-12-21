// Draws the app icons (PNG) from the logo drawings in ../docs, so they can be made again
// at any time: ./dev npm run icons. The output goes to static/ and is committed.
//
//   favicon.svg, favicon-dark.svg  the simplified drawing (docs/icon-small.svg), light and dark colours
//   icon-192.png, icon-512.png     the full drawing on white, purpose "any"
//   icon-maskable-192/512.png      white pump and coral heart on teal; everything inside the
//                                  safe zone (a circle of 40 % of the width), so any mask fits
//   apple-touch-icon.png (180)     like "any", opaque (iOS fills transparency with black)
import { Resvg } from '@resvg/resvg-js';
import { readFileSync, writeFileSync } from 'node:fs';

const docs = new URL('../../docs/', import.meta.url);
const out = new URL('../static/', import.meta.url);
const read = (name) => readFileSync(new URL(name, docs), 'utf8');

const TEAL = '#007a7a';
const TEAL_DARK = '#3fd0cb';
const WHITE = '#ffffff';

/** The drawing inside `<svg ...>` (the logos are 64 x 64 units). */
const inner = (svg) =>
	svg.slice(svg.indexOf('>', svg.indexOf('<svg')) + 1, svg.lastIndexOf('</svg>'));
const recolour = (svg, to) => svg.replaceAll(TEAL, to);

const full = inner(read('logo-light.svg'));
const small = read('icon-small.svg');

// Drawing extent in units (pump 7..55 wide, 6..59 high) and its centre.
const CENTRE = [31, 32.5];
const HALF_DIAGONAL = Math.hypot(24, 26.5);

function svgOf(size, body) {
	return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">${body}</svg>`;
}

/** The full drawing on white, with `margin` (share of the width) on every side. */
function anyIcon(size, margin = 0.1) {
	const scale = (size * (1 - 2 * margin)) / 64;
	const x = size / 2 - CENTRE[0] * scale;
	const y = size / 2 - CENTRE[1] * scale;
	return svgOf(
		size,
		`<rect width="${size}" height="${size}" fill="${WHITE}"/><g transform="translate(${x} ${y}) scale(${scale})">${full}</g>`
	);
}

/** White pump on teal, the whole drawing inside the circle of 40 % of the width. */
function maskableIcon(size) {
	const scale = (0.4 * size) / HALF_DIAGONAL;
	const x = size / 2 - CENTRE[0] * scale;
	const y = size / 2 - CENTRE[1] * scale;
	return svgOf(
		size,
		`<rect width="${size}" height="${size}" fill="${TEAL}"/><g transform="translate(${x} ${y}) scale(${scale})">${recolour(full, WHITE)}</g>`
	);
}

const png = (svg, size) =>
	new Resvg(svg, { fitTo: { mode: 'width', value: size } }).render().asPng();

const files = {
	'favicon.svg': small.replace(/ width="96" height="96"/, ''),
	'favicon-dark.svg': recolour(small, TEAL_DARK).replace(/ width="96" height="96"/, '')
};
for (const size of [192, 512]) {
	files[`icon-${size}.png`] = png(anyIcon(size), size);
	files[`icon-maskable-${size}.png`] = png(maskableIcon(size), size);
}
files['apple-touch-icon.png'] = png(anyIcon(180, 0.12), 180);

for (const [name, content] of Object.entries(files)) {
	writeFileSync(new URL(name, out), content);
	console.log(`wrote static/${name}`);
}
