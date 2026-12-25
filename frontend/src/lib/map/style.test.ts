import { expect, it } from 'vitest';
import * as basemaps from '@protomaps/basemaps';
import type { MapTiles } from '#lib/api/client.ts';
import { existsSync } from 'node:fs';
import { fontAddress, pinLayers, styleOf } from './style.ts';

const origin = 'https://gefuel.example';
const own: MapTiles = {
	kind: 'vector',
	url: '/api/v1/map/{z}/{x}/{y}',
	max_zoom: 13,
	countries: ['CH']
};

it('takes the own map, its fonts and its symbols from this server only', () => {
	for (const look of ['light', 'dark'] as const) {
		const style = styleOf(own, look, 'de', origin, basemaps);
		const addresses = JSON.stringify(style).match(/https?:\/\/[^"]*/g) ?? [];
		expect(addresses.length).toBeGreaterThan(2);
		expect(addresses.filter((url) => !url.startsWith(`${origin}/`))).toEqual([]);
		expect(existsSync(`static/map/symbols/${look}@2x.png`)).toBe(true);
	}
});

it('has every font that a style names', () => {
	const layers = [
		...styleOf(own, 'light', 'de', origin, basemaps).layers,
		...pinLayers('light', '#000')
	];
	const names = new Set(JSON.stringify(layers).match(/Noto Sans [A-Z][a-z]+(?=")/g));
	expect(names.size).toBeGreaterThan(1);
	for (const name of names)
		expect(existsSync(`static/map/fonts/${name}/0-255.pbf`), name).toBe(true);
});

it('asks for the blocks of characters that are there, and for an empty one instead of the others', () => {
	const file = (block: string) => `${origin}/map/fonts/Noto%20Sans%20Regular/${block}.pbf`;
	expect(fontAddress(file('0-255'))).toBe(file('0-255'));
	expect(fontAddress(file('1536-1791'))).toBe(`${origin}/map/fonts/none.pbf`);
	expect(existsSync('static/map/fonts/none.pbf')).toBe(true);
});
