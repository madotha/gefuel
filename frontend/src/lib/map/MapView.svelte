<script lang="ts">
	import type { GeoJSONSource, Map, Marker, MapMouseEvent } from 'maplibre-gl';
	import { onMount, untrack } from 'svelte';
	import type { MapArea, MapTiles } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { Icon } from '#lib/ui/index.ts';
	import { loadBasemaps, loadLibrary } from './library.ts';
	import { areaOf, degrees, type Point, type Spot } from './spots.ts';
	import {
		drawPin,
		featuresOf,
		fontAddress,
		PIN_RATIO,
		pinLayers,
		pinSources,
		styleOf,
		type Look
	} from './style.ts';

	/**
	 * The map itself: stations as pins, the location, a pin of one's own. Everything it can do, the list can do as well. The
	 * library is loaded when this appears, and nothing of the map stays when it goes.
	 */
	interface Props {
		tiles: MapTiles;
		spots: readonly Spot[];
		here: Point | null;
		/** The one that is spoken about: it is marked. */
		chosen: Spot | null;
		/** The middle of a place the distances count from: a ring. */
		ring?: Point | null;
		/** A new pin; it can be dragged. */
		pin?: Point | null;
		start: { at: Point; zoom: number };
		/** The map stands still. Null: the area is too large for single stations. */
		onmoved: (area: MapArea | null, middle: Point) => void;
		onchoose: (spot: Spot) => void;
		/** A long press, a click with the right button, or the pin was dragged there. Left out: there are no new pins. */
		onpin?: (at: Point) => void;
		/** What is told about the chosen one covers this part of the map. */
		covered?: 'below' | 'right';
		/**
		 * There is no map (any more). `unsupported`: this device cannot draw one; `lost`: the system took it away; `blocked`:
		 * the page still has the rules from before the live picture was switched on.
		 */
		onfail: (why: 'unsupported' | 'lost' | 'blocked' | 'loading') => void;
	}

	let {
		tiles,
		spots,
		here,
		chosen,
		ring = null,
		pin = null,
		start,
		onmoved,
		onchoose,
		onpin,
		covered = 'below',
		onfail
	}: Props = $props();

	/** About as wide as a panel at the right is, with its margin. */
	const PANEL = 360;

	let container: HTMLDivElement;
	let pinElement: HTMLDivElement;
	let map = $state.raw<Map | null>(null);
	/** The layers of the pins are there (again, after another style). */
	let ready = $state(false);
	let marker: Marker | null = null;

	const pointOf = ({ lat, lng }: { lat: number; lng: number }): Point => ({
		lat: degrees(lat),
		// Around the world once more it is the same place.
		lon: degrees(((((lng + 180) % 360) + 360) % 360) - 180)
	});

	export function goTo(at: Point, zoom: number): void {
		map?.easeTo({ center: [Number(at.lon), Number(at.lat)], zoom });
	}
	export const middle = (): Point | null => (map ? pointOf(map.getCenter()) : null);

	const look = (): Look =>
		// Ready pictures are always light, and so is what lies on them.
		tiles.kind === 'vector' && document.documentElement.dataset.theme === 'dark' ? 'dark' : 'light';
	const accent = () =>
		look() === 'dark'
			? getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()
			: '#007a7a';

	function data(id: string, spots: readonly Spot[]) {
		(map?.getSource(id) as GeoJSONSource | undefined)?.setData(featuresOf(spots));
	}

	function tell() {
		if (!map) return;
		const bounds = map.getBounds();
		onmoved(
			areaOf(bounds.getSouth(), bounds.getWest(), bounds.getNorth(), bounds.getEast()),
			pointOf(map.getCenter())
		);
	}

	/** What is asked about it covers a part of the map: away from there, and into view when it was chosen in the list. */
	function lift(at: Point) {
		const place: [number, number] = [Number(at.lon), Number(at.lat)];
		const { clientWidth: width, clientHeight: height } = container;
		const now = map?.project(place);
		if (!map || !now) return;
		const right = covered === 'right';
		const [across, down] = right ? [width - PANEL, height] : [width, height * 0.4];
		if (now.y > down || now.y < 40 || now.x < 0 || now.x > across)
			map.easeTo({ center: place, offset: right ? [-PANEL / 2, 0] : [0, -height * 0.25] });
	}

	/** What is under the finger, which is not as exact as a mouse. */
	async function tapped({ point }: MapMouseEvent) {
		if (!map || !ready) return;
		const near = 12;
		const found = map.queryRenderedFeatures(
			[
				[point.x - near, point.y - near],
				[point.x + near, point.y + near]
			],
			{ layers: ['own', 'others', 'clusters'] }
		);
		for (const layer of ['own', 'others']) {
			const key = found.find((feature) => feature.layer.id === layer)?.properties.key;
			const spot = spots.find((one) => one.key === key);
			if (spot) return onchoose(spot);
		}
		const cluster = found.find((feature) => feature.layer.id === 'clusters');
		if (cluster?.geometry.type !== 'Point') return;
		const source = map.getSource('others') as GeoJSONSource;
		const zoom = await source
			.getClusterExpansionZoom(Number(cluster.properties.cluster_id))
			.catch(() => null);
		const [lon, lat] = cluster.geometry.coordinates;
		if (zoom !== null) map?.easeTo({ center: [lon, lat], zoom: zoom + 0.5 });
	}

	onMount(() => {
		let gone = false;
		let stop = () => {};
		void (async () => {
			let library: Awaited<ReturnType<typeof loadLibrary>>;
			let basemaps: Awaited<ReturnType<typeof loadBasemaps>> | null;
			try {
				[library, basemaps] = await Promise.all([
					loadLibrary(),
					tiles.kind === 'vector' ? loadBasemaps() : null
				]);
			} catch {
				if (!gone) onfail('loading');
				return;
			}
			if (gone) return;
			const style = () => {
				const base = styleOf(tiles, look(), getLocale(), location.origin, basemaps);
				return {
					...base,
					sources: { ...base.sources, ...pinSources() },
					layers: [...base.layers, ...pinLayers(look(), accent())]
				};
			};
			let made: Map;
			try {
				made = new library.Map({
					container,
					style: style(),
					center: [Number(start.at.lon), Number(start.at.lat)],
					zoom: start.zoom,
					maxZoom: 18,
					maxPitch: 0,
					dragRotate: false,
					touchPitch: false,
					pitchWithRotate: false,
					// The dialog names it in a line that is always there.
					attributionControl: false,
					locale: { 'Map.Title': m.map_label() },
					transformRequest: (url, type) => ({ url: type === 'Glyphs' ? fontAddress(url) : url })
				});
			} catch {
				// No WebGL2.
				onfail('unsupported');
				return;
			}
			made.touchZoomRotate.disableRotation();
			made.keyboard.disableRotation();

			made.on('style.load', () => {
				for (const id of ['own', 'others'])
					made.addImage(`pin-${id}`, drawPin(id === 'own', look(), accent()), {
						pixelRatio: PIN_RATIO
					});
				ready = true;
			});
			made.on('moveend', tell);
			// A finger that is lifted after a long press is no tap.
			let held = false;
			made.on('touchstart', () => (held = false));
			made.on('mousedown', () => (held = false));
			made.on('contextmenu', (event) => {
				if (!onpin) return;
				held = event.originalEvent.type === 'contextmenu' && !event.originalEvent.isTrusted;
				onpin(pointOf(event.lngLat));
			});
			made.on('click', (event) => {
				if (held) held = false;
				else void tapped(event);
			});
			made.on('webglcontextlost', () => onfail('lost'));
			// A tile that does not come is drawn as nothing. What it means (signed out, no connection) the request for the
			// stations tells.
			made.on('error', () => undefined);
			map = made;
			tell();

			const themes = new MutationObserver(() => {
				ready = false;
				made.setStyle(style(), { diff: false });
			});
			if (tiles.kind === 'vector')
				themes.observe(document.documentElement, { attributeFilter: ['data-theme'] });
			const blocked = (event: SecurityPolicyViolationEvent) => {
				// `blockedURI` can also be a word such as `inline`.
				if (/^https?:/.test(tiles.url) && event.blockedURI.startsWith(new URL(tiles.url).origin))
					onfail('blocked');
			};
			document.addEventListener('securitypolicyviolation', blocked);

			marker = new library.Marker({ element: pinElement, anchor: 'bottom', draggable: true });
			marker.on('dragend', () => {
				if (marker) onpin?.(pointOf(marker.getLngLat()));
			});
			stop = () => {
				document.removeEventListener('securitypolicyviolation', blocked);
				themes.disconnect();
				marker?.remove();
				made.remove();
			};
		})();
		return () => {
			gone = true;
			map = null;
			stop();
		};
	});

	$effect(() => {
		if (!ready) return;
		data(
			'own',
			spots.filter(({ station }) => station)
		);
		data(
			'others',
			spots.filter(({ station }) => !station)
		);
	});
	$effect(() => {
		if (ready) data('chosen', chosen ? [chosen] : []);
		const at = chosen?.at;
		if (map && at) untrack(() => lift(at));
	});
	const bare = (key: string, at: Point | null): Spot[] =>
		at ? [{ key, station: null, map: null, close: null, at }] : [];
	$effect(() => {
		if (ready) data('here', bare('here', here));
	});
	$effect(() => {
		if (ready) data('ring', bare('ring', ring));
	});
	$effect(() => {
		const at = pin;
		if (!map) return;
		untrack(() => {
			if (at && map) {
				marker?.setLngLat([Number(at.lon), Number(at.lat)]).addTo(map);
				lift(at);
			} else marker?.remove();
		});
	});
</script>

<div class="view">
	<div class="map" bind:this={container}></div>
	<!-- The map moves it to its place. With the keyboard the map is moved under the cross instead. -->
	<div class="hidden">
		<div class="new-pin" aria-hidden="true" bind:this={pinElement}>
			<svg viewBox="0 0 32 40" width="40" height="50">
				<path d="M16 39S2 25 2 15a14 14 0 0 1 28 0C30 25 16 39 16 39z" />
				<path class="plus" d="M16 8v14M9 15h14" />
			</svg>
		</div>
	</div>
	{#if map && onpin && !pin && !chosen}
		<div class="cross" aria-hidden="true"></div>
	{/if}
	{#if map}
		<div class={['zoom', { aside: covered === 'right' }]}>
			<button type="button" aria-label={m.map_zoom_in()} onclick={() => map?.zoomIn()}>
				<Icon name="plus" size={20} weight={2.4} />
			</button>
			<button type="button" aria-label={m.map_zoom_out()} onclick={() => map?.zoomOut()}>
				<Icon name="minus" size={20} weight={2.4} />
			</button>
		</div>
	{:else}
		<p class="wait" role="status">{m.map_loading()}</p>
	{/if}
</div>

<style>
	.view,
	.map {
		position: absolute;
		inset: 0;
	}
	.view {
		overflow: hidden;
		background: var(--bg);
		/* The system's own long press (a magnifier, a menu) would come before the map's. */
		-webkit-touch-callout: none;
		-webkit-user-select: none;
		user-select: none;
	}
	.view :global(canvas:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: -3px;
	}
	.hidden {
		display: none;
	}
	.new-pin {
		cursor: grab;
	}
	.new-pin svg {
		display: block;
		filter: drop-shadow(0 2px 3px rgb(0 0 0 / 0.4));
	}
	.new-pin path {
		fill: #b81419;
		stroke: #ffffff;
		stroke-width: 1.5;
	}
	.new-pin .plus {
		fill: none;
		stroke-width: 3;
		stroke-linecap: round;
	}
	.cross {
		position: absolute;
		inset: calc(50% - 14px) auto auto calc(50% - 14px);
		width: 28px;
		height: 28px;
		/* Dark on light: to be seen on every map. */
		background:
			linear-gradient(#111, #111) center / 2px 100% no-repeat,
			linear-gradient(#111, #111) center / 100% 2px no-repeat,
			linear-gradient(#fff, #fff) center / 6px 100% no-repeat,
			linear-gradient(#fff, #fff) center / 100% 6px no-repeat;
		pointer-events: none;
	}
	.zoom {
		position: absolute;
		inset: var(--space-3) var(--space-3) auto auto;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		border: 1px solid var(--separator);
		border-radius: var(--radius-control);
		background: var(--surface);
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.25);
	}
	.aside {
		inset: var(--space-3) auto auto var(--space-3);
	}
	.zoom button {
		display: grid;
		place-items: center;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent-text);
		cursor: pointer;
	}
	.zoom button + button {
		border-top: 1px solid var(--separator);
	}
	.zoom button:focus-visible {
		outline-offset: -3px;
	}
	.wait {
		position: absolute;
		inset: 40% var(--space-4) auto;
		color: var(--text-secondary);
		text-align: center;
	}
</style>
