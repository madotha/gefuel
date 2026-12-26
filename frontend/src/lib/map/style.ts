import type * as Basemaps from '@protomaps/basemaps';
import type { LayerSpecification, StyleSpecification } from 'maplibre-gl';
import type { MapTiles } from '#lib/api/client.ts';
import { icons } from '#lib/ui/icons.ts';
import { spotName, type Spot } from './spots.ts';

/** How the map and what lies on it are drawn. Fonts and symbols are the app's own files (static/map). */

export type Look = 'light' | 'dark';

const FONTS = '/map/fonts';
/** The blocks of 256 characters there are: Latin, Greek, Cyrillic, punctuation. */
const BLOCKS = new Set([0, 256, 512, 768, 1024, 7680, 8192]);
/** In a map of a country lies the world from above, with names in every script. Those are left out, not asked for in vain. */
export function fontAddress(url: string): string {
	const start = /\/(\d+)-\d+\.pbf$/.exec(url)?.[1];
	return start === undefined || BLOCKS.has(Number(start))
		? url
		: url.replace(/[^/]*\/[^/]*$/, 'none.pbf');
}

/** `basemaps`: only for vector tiles. */
export function styleOf(
	tiles: MapTiles,
	look: Look,
	language: string,
	origin: string,
	basemaps: typeof Basemaps | null
): StyleSpecification {
	const url = tiles.url.startsWith('/') ? origin + tiles.url : tiles.url;
	const style = { version: 8 as const, glyphs: `${origin}${FONTS}/{fontstack}/{range}.pbf` };
	if (!basemaps) {
		return {
			...style,
			sources: { map: { type: 'raster', tiles: [url], tileSize: 256, maxzoom: tiles.max_zoom } },
			layers: [{ id: 'map', type: 'raster', source: 'map' }]
		};
	}
	// Shops and the like would lie among the stations.
	const layers = (
		basemaps.layers('map', basemaps.namedFlavor(look), { lang: language }) as LayerSpecification[]
	).filter(({ id }) => id !== 'pois');
	return {
		...style,
		sprite: `${origin}/map/symbols/${look}`,
		sources: { map: { type: 'vector', tiles: [url], maxzoom: tiles.max_zoom } },
		layers
	};
}

const point = (lon: string, lat: string) => ({
	type: 'Point' as const,
	coordinates: [Number(lon), Number(lat)]
});

/** The stations for the map; `key` leads back to them. */
export const featuresOf = (spots: readonly Spot[]) => ({
	type: 'FeatureCollection' as const,
	features: spots.map((spot) => ({
		type: 'Feature' as const,
		geometry: point(spot.at.lon, spot.at.lat),
		properties: { key: spot.key, name: spotName(spot) }
	}))
});

export const PIN_SIZE = 32;

/**
 * The vehicle's stations are drops with a check mark, the others signs with a pump: told apart without colours. The point of
 * both is the middle of their lower edge.
 */
export function drawPin(own: boolean, look: Look, accent: string): ImageData {
	const scale = 3;
	const canvas = document.createElement('canvas');
	canvas.width = canvas.height = PIN_SIZE * scale;
	const pen = canvas.getContext('2d') as CanvasRenderingContext2D;
	pen.scale(scale, scale);
	pen.lineCap = pen.lineJoin = 'round';
	const [paper, ink] = look === 'dark' ? ['#1c1c1e', '#ffffff'] : ['#ffffff', '#111111'];
	const symbol = (path: string, x: number, y: number, size: number, width: number) => {
		pen.save();
		pen.translate(x, y);
		pen.scale(size / 24, size / 24);
		pen.lineWidth = width;
		pen.stroke(new Path2D(path));
		pen.restore();
	};
	pen.beginPath();
	if (own) {
		pen.moveTo(16, 31);
		pen.bezierCurveTo(16, 31, 3, 21, 3, 13);
		pen.arc(16, 13.5, 12.5, Math.PI, 0);
		pen.bezierCurveTo(29, 21, 16, 31, 16, 31);
		pen.fillStyle = accent;
		pen.strokeStyle = paper;
		pen.lineWidth = 1.5;
		pen.fill();
		pen.stroke();
		pen.strokeStyle = look === 'dark' ? '#062120' : '#ffffff';
		symbol(icons.check, 8, 5.5, 16, 4);
	} else {
		pen.roundRect(5, 7, 22, 22, 5);
		pen.fillStyle = paper;
		pen.strokeStyle = ink;
		pen.lineWidth = 2;
		pen.fill();
		pen.stroke();
		symbol(icons.fuel, 8.5, 10.5, 15, 2.4);
	}
	return pen.getImageData(0, 0, canvas.width, canvas.height);
}
export const PIN_RATIO = 3;

const none = { type: 'FeatureCollection' as const, features: [] };

/** Above the map: the location, the others (many close together as one circle with their number), the own ones, the chosen one. */
export function pinSources(): StyleSpecification['sources'] {
	return {
		here: { type: 'geojson', data: none },
		ring: { type: 'geojson', data: none },
		chosen: { type: 'geojson', data: none },
		others: { type: 'geojson', data: none, cluster: true, clusterRadius: 36, clusterMaxZoom: 13 },
		own: { type: 'geojson', data: none }
	};
}

export function pinLayers(look: Look, accent: string): LayerSpecification[] {
	const [paper, ink] = look === 'dark' ? ['#1c1c1e', '#ffffff'] : ['#ffffff', '#111111'];
	const pin = (id: 'own' | 'others'): LayerSpecification => ({
		id,
		type: 'symbol',
		source: id,
		...(id === 'others' ? { filter: ['!', ['has', 'point_count']] } : {}),
		layout: {
			'icon-image': `pin-${id}`,
			'icon-anchor': 'bottom',
			'icon-allow-overlap': true,
			'icon-ignore-placement': true,
			'text-field': ['step', ['zoom'], '', 12, ['get', 'name']],
			'text-font': ['Noto Sans Medium'],
			'text-size': 12,
			'text-anchor': 'top',
			'text-offset': [0, 0.2],
			'text-max-width': 8,
			'text-optional': true
		},
		paint: { 'text-color': ink, 'text-halo-color': paper, 'text-halo-width': 1.5 }
	});
	return [
		{
			id: 'ring',
			type: 'circle',
			source: 'ring',
			paint: {
				'circle-radius': 11,
				'circle-opacity': 0,
				'circle-stroke-color': accent,
				'circle-stroke-width': 4
			}
		},
		{
			id: 'here',
			type: 'circle',
			source: 'here',
			paint: {
				'circle-radius': 7,
				'circle-color': '#1a6fe8',
				'circle-stroke-color': '#ffffff',
				'circle-stroke-width': 3
			}
		},
		{
			id: 'clusters',
			type: 'circle',
			source: 'others',
			filter: ['has', 'point_count'],
			paint: {
				'circle-radius': 17,
				'circle-color': paper,
				'circle-stroke-color': ink,
				'circle-stroke-width': 2
			}
		},
		{
			id: 'cluster-numbers',
			type: 'symbol',
			source: 'others',
			filter: ['has', 'point_count'],
			layout: {
				'text-field': ['get', 'point_count_abbreviated'],
				'text-font': ['Noto Sans Medium'],
				'text-size': 13,
				'text-allow-overlap': true
			},
			paint: { 'text-color': ink }
		},
		{
			id: 'chosen',
			type: 'circle',
			source: 'chosen',
			paint: {
				'circle-radius': 23,
				'circle-translate': [0, -16],
				'circle-color': accent,
				'circle-opacity': 0.25,
				'circle-stroke-color': ink,
				'circle-stroke-width': 3
			}
		},
		pin('others'),
		pin('own')
	];
}
