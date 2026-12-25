import type * as Basemaps from '@protomaps/basemaps';
import basemapsUrl from '@protomaps/basemaps?url';
import type * as MapLibre from 'maplibre-gl';
import cssUrl from 'maplibre-gl/dist/maplibre-gl.css?url';
import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
import libraryUrl from 'maplibre-gl/dist/maplibre-gl.mjs?url';

/**
 * The library that draws the map, loaded only when a map is opened. As files of their own (`?url`) and not as a part of the
 * app: so the service worker can tell them apart and leaves them out of the first download (src/service-worker.ts), and the
 * library's worker is an ordinary address, which the CSP asks for.
 */
let styles: Promise<void> | undefined;

const loadStyles = () =>
	(styles ??= new Promise((done, failed) => {
		const link = document.createElement('link');
		link.rel = 'stylesheet';
		link.href = cssUrl;
		link.onload = () => done();
		link.onerror = () => {
			link.remove();
			styles = undefined;
			failed(new Error('the style sheet of the map cannot be loaded'));
		};
		document.head.append(link);
	}));

export type Library = typeof MapLibre;

export async function loadLibrary(): Promise<Library> {
	const [library] = await Promise.all([
		import(/* @vite-ignore */ libraryUrl) as Promise<Library>,
		loadStyles()
	]);
	library.setWorkerUrl(workerUrl);
	return library;
}

/** How the maps of countries look; not needed for ready pictures. */
export const loadBasemaps = () =>
	import(/* @vite-ignore */ basemapsUrl) as Promise<typeof Basemaps>;
