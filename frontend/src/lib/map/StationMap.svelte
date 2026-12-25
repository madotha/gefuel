<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type FoundOnMap,
		type MapArea,
		type MapInfo,
		type MapPlace,
		type MapStation,
		type Station
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { canLocate, locate, problemText } from '#lib/history/position.ts';
	import { feel, move } from '#lib/motion/index.ts';
	import { stationsOf } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { COMPARED, distanceText } from '#lib/stops/nearby.ts';
	import { nameKey, visitsText, type StationValues } from '#lib/stops/stations.ts';
	import { reloadFresh } from '#lib/pwa/shell.ts';
	import { Button, Icon, Notice, SegmentedControl, TextField } from '#lib/ui/index.ts';
	import { currentViewport, keyboardOpen } from '#lib/ui/keyboard.ts';
	import { liveAgreed, agreeToLive, mayAsk, setAsking } from './asking.ts';
	import MapView from './MapView.svelte';
	import { Newest } from './newest.ts';
	import {
		addressOf,
		areaAround,
		byDistance,
		closest,
		distanceTo,
		lastPlace,
		mapName,
		merge,
		otherMapName,
		spotName,
		valuesOfSpot,
		type Point,
		type Spot
	} from './spots.ts';

	/**
	 * Finding a station one is not at: the vehicle's own ones and those of OpenStreetMap, on a map or in a list, by place, name
	 * or distance, or as a pin of one's own. The list can do everything without the map. It lies over the form, which gets
	 * the chosen station.
	 */
	interface Props {
		vehicleId: string;
		info: MapInfo;
		ontake: (station: StationValues) => void;
		onclose: () => void;
	}

	let { vehicleId, info, ontake, onclose }: Props = $props();

	const id = $props.id();
	/** The list shows what is this near, in km to each side, and at most so many. */
	const AROUND_KM = 15;
	const ROWS = 40;
	const OWN_ROWS = 8;
	const TYPING_MS = 250;
	const MOVING_MS = 250;
	/** Without a location and without a station so far: Europe. */
	const EUROPE = { at: { lat: '49', lon: '10' }, zoom: 3.5 };
	const ZOOM = { here: 13, last: 12, city: 11, town: 12, village: 13 };

	let dialog: HTMLDialogElement;
	let title: HTMLElement;
	let panel = $state<HTMLElement>();
	let own = $state.raw<Station[]>([]);
	/** What the map knows around `middle`, or in the part that is shown. */
	let around = $state.raw<MapStation[]>([]);
	/** There are more in that part than can be shown, or it is too large to ask for any. */
	let crowded = $state(false);
	let found = $state.raw<FoundOnMap | null>(null);
	let text = $state('');
	/** The device's location; only here, and only as long as this is open. */
	let here = $state.raw<Point | null>(null);
	let locating = $state(false);
	/** Where the list is about: the location, the last station, or a place that was chosen. */
	let middle = $state.raw<Point | null>(null);
	let place = $state.raw<MapPlace | null>(null);
	let loaded = $state(false);
	let message = $state('');
	let announced = $state('');
	/** What is asked or told about one station. */
	type Step =
		| { kind: 'spot' | 'ask' | 'rename'; spot: Spot }
		/** A new pin: close to a station that is known, or to be named. */
		| { kind: 'near'; spot: Spot }
		| { kind: 'name' };
	let step = $state.raw<Step | null>(null);
	let typedName = $state('');

	// ---- The map, when there is a picture for it ----

	const searching = $derived(text.trim() !== '');
	const live = $derived(info.picture === 'osm');
	let agreed = $state(liveAgreed());
	/** Why there is no map although there is a picture. */
	let failed = $state<'unsupported' | 'lost' | 'blocked' | 'loading' | null>(null);
	let view = $state<'map' | 'list'>('map');
	let start = $state.raw<{ at: Point; zoom: number } | null>(null);
	let map = $state<MapView>();
	let pin = $state.raw<Point | null>(null);
	const choice = $derived(info.tiles !== null && failed !== 'unsupported' && failed !== 'blocked');
	/** It is there, maybe below the list. */
	const mapped = $derived(choice && failed === null && (agreed || !live));
	const listed = $derived(!choice || view === 'list' || searching);
	const asksLive = $derived(choice && live && !agreed && view === 'map' && !searching);

	function setView(next: string) {
		view = next === 'list' ? 'list' : 'map';
		// Taken away by the system, or not loaded: once more.
		if (view === 'map' && (failed === 'lost' || failed === 'loading')) {
			start = middle ? { at: middle, zoom: ZOOM.last } : start;
			failed = null;
			message = '';
		}
	}

	function noMap(why: NonNullable<typeof failed>) {
		failed = why;
		view = 'list';
		if (pin) void show(null);
		if (why === 'unsupported') message = m.map_unsupported();
		else if (why === 'lost') message = m.map_lost();
		else if (why === 'loading') message = m.map_not_loaded();
		else message = m.map_blocked();
		// The list was about the part the map showed.
		if (middle) void loadArea(areaAround(middle, AROUND_KM));
	}

	function moved(area: MapArea | null, now: Point) {
		middle = now;
		if (area) void loadArea(area, MOVING_MS);
		else {
			areas.stop();
			around = [];
			crowded = true;
		}
	}

	const areas = new Newest();
	const searches = new Newest();
	const details = new Newest();

	const spots = $derived(merge(own, around));
	const results = $derived.by(() => {
		if (!found) return null;
		const wanted = nameKey(text);
		return merge(
			own.filter(({ name }) => nameKey(name).includes(wanted)),
			found.stations
		);
	});
	/** Nearest first where the distance is known, else as they come: the most visited first. */
	const sorted = (list: Spot[]) => (here ? byDistance(list, here) : list);
	const mine = $derived(
		sorted((results ?? spots).filter(({ station }) => station)).slice(0, OWN_ROWS)
	);
	const others = $derived.by(() => {
		const list = (results ?? spots).filter(({ station }) => !station);
		return (results || !middle ? list : byDistance(list, middle)).slice(0, ROWS);
	});

	/** Out of the form it belongs to: its fields and keys are not the form's. */
	function outside(node: HTMLDialogElement) {
		document.body.append(node);
		node.showModal();
		title.focus({ preventScroll: true });
		void move(
			node,
			[
				{ transform: 'translateY(2rem)', opacity: 0 },
				{ transform: 'none', opacity: 1 }
			],
			feel('in')
		);
	}

	// The keyboard of a phone covers the lower part: the dialog ends above it, so everything can be reached.
	$effect(() => {
		const visual = window.visualViewport;
		const follow = () => {
			const viewport = currentViewport();
			const typing = keyboardOpen(viewport);
			dialog.style.setProperty('--room', typing ? `${viewport.visualHeight}px` : '');
			dialog.style.setProperty('--room-top', typing ? `${viewport.offsetTop}px` : '');
			dialog.classList.toggle('typing', typing);
		};
		follow();
		visual?.addEventListener('resize', follow);
		visual?.addEventListener('scroll', follow);
		return () => {
			visual?.removeEventListener('resize', follow);
			visual?.removeEventListener('scroll', follow);
		};
	});

	async function refused(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) await goto(resolve(target), { invalidateAll: true });
		else message = failureMessage(failure);
	}

	async function loadArea(area: MapArea, wait = 0) {
		try {
			const answer = await areas.ask((cancel) => api.mapStations(vehicleId, area, cancel), wait);
			if (!answer) return;
			around = answer.stations;
			crowded = answer.more;
			loaded = true;
		} catch (caught) {
			await refused(caught);
		}
	}

	/** The map goes there and tells what it shows; without one the list is about what is around. */
	function lookAt(point: Point, zoom: number) {
		middle = point;
		// For a map that is still being loaded.
		start = { at: point, zoom };
		if (!mapped) void loadArea(areaAround(point, AROUND_KM));
		else map?.goTo(point, zoom);
	}

	/** `asked`: on a tap. Else a refusal needs no words: the list is there without distances. */
	async function findMe(asked: boolean) {
		if (locating) return;
		locating = true;
		message = '';
		if (!asked) setAsking(false);
		const answer = await locate();
		locating = false;
		if (typeof answer === 'string') {
			setAsking(answer !== 'denied');
			if (asked) message = problemText(answer);
			return;
		}
		setAsking(true);
		here = { lat: answer.lat, lon: answer.lon };
		// Meanwhile a place was chosen: the location only adds the distances.
		if (!asked && place) return;
		place = null;
		lookAt(here, ZOOM.here);
	}

	onMount(() => {
		void stationsOf(page.data.me?.id, vehicleId, '', COMPARED).then(
			(stations) => {
				own = stations;
				const last = lastPlace(stations);
				if (middle) return;
				if (last) lookAt(last, ZOOM.last);
				else start = EUROPE;
			},
			// The map's stations are there without them.
			() => (start ??= EUROPE)
		);
		if (canLocate() && mayAsk()) void findMe(false);
	});
	onDestroy(() => {
		for (const requests of [areas, searches, details]) requests.stop();
	});

	async function search(wait: number) {
		message = '';
		if (!searching) {
			searches.stop();
			found = null;
			return;
		}
		const wanted = text.trim();
		try {
			const answer = await searches.ask(
				(cancel) => api.searchMap(vehicleId, wanted, here ?? middle, cancel),
				wait
			);
			if (!answer) return;
			found = answer;
			await tick();
			const stations = mine.length + others.length;
			announced =
				stations + answer.places.length === 0
					? m.map_found_none()
					: m.map_found({ stations: String(stations), places: String(answer.places.length) });
		} catch (caught) {
			await refused(caught);
		}
	}

	function clearSearch() {
		text = '';
		void search(0);
	}

	function goTo(chosen: MapPlace) {
		clearSearch();
		place = chosen;
		lookAt({ lat: chosen.lat, lon: chosen.lon }, ZOOM[chosen.kind]);
		title.focus();
	}

	// ---- One station ----

	let opener: Element | null = null;

	async function show(next: typeof step) {
		if (!step) opener = document.activeElement;
		step = next;
		if (next?.kind !== 'near' && next?.kind !== 'name') pin = null;
		await tick();
		if (next) panel?.querySelector('h3')?.focus();
		else if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
	}

	/** An own station from another area: what the map knows of it is asked first. */
	async function choose(spot: Spot) {
		let known = spot;
		if (!spot.map) {
			try {
				const answer = await details.ask((cancel) =>
					api.mapStations(vehicleId, areaAround(spot.at, 0.2), cancel)
				);
				if (!answer) return;
				known = merge(own, answer.stations).find(({ station }) => station === spot.station) ?? spot;
			} catch {
				// It can be taken over as it is.
			}
		}
		await show({ kind: known.close ? 'ask' : 'spot', spot: known });
	}

	/** Set on the map, or dragged there. A known station close by comes first: it may be meant. */
	async function newPin(at: Point) {
		if (step?.kind !== 'name') typedName = '';
		pin = at;
		let known = spots;
		try {
			const answer = await details.ask((cancel) =>
				api.mapStations(vehicleId, areaAround(at, 0.2), cancel)
			);
			if (!answer) return;
			known = merge(own, answer.stations);
		} catch {
			// What is on the map already has to do.
		}
		const spot = closest(known, at);
		await show(spot ? { kind: 'near', spot } : { kind: 'name' });
	}

	function takePin() {
		if (!pin || typedName.trim() === '') return;
		ontake({
			station_name: typedName.trim(),
			station_lat: pin.lat,
			station_lon: pin.lon,
			station_osm_id: ''
		});
	}

	const take = (spot: Spot, name?: string) => ontake(valuesOfSpot(spot, name));

	function rename(spot: Spot) {
		typedName = spotName(spot);
		void show({ kind: 'rename', spot });
	}

	function escape(event: Event) {
		event.preventDefault();
		if (step) void show(null);
		else onclose();
	}

	const meta = (spot: Spot) =>
		[addressOf(spot.map), here && distanceText(distanceTo(spot, here))].filter(Boolean).join(' · ');
</script>

{#snippet row(spot: Spot)}
	<li>
		<button type="button" class="row" onclick={() => void choose(spot)}>
			<span class={['shape', { own: spot.station }]}>
				<Icon name={spot.station ? 'check' : 'fuel'} size={16} weight={spot.station ? 3 : 2} />
			</span>
			<span class="words">
				<span class="name">{spotName(spot)}</span>
				<span class="meta">
					{meta(spot) || (spot.station ? visitsText(spot.station) : '')}
				</span>
			</span>
			<Icon name="right" size={16} weight={2.4} />
		</button>
	</li>
{/snippet}

{#snippet list()}
	{#if message}<Notice>{message}</Notice>{/if}
	{#if failed === 'blocked'}
		<Button variant="tinted" onclick={() => void reloadFresh()}>{m.map_reload()}</Button>
	{/if}
	{#if !found && canLocate()}<div class="tools">{@render myLocation()}</div>{/if}
	{#if found && mine.length + others.length + found.places.length === 0}
		<p class="text">{m.map_found_none()}</p>
	{/if}
	{#if found?.places.length}
		<h3 class="group">{m.map_places()}</h3>
		<ul class="card">
			{#each found.places as one (`${one.name}|${one.lat}|${one.lon}`)}
				<li>
					<button type="button" class="row" onclick={() => goTo(one)}>
						<Icon name="pin" size={22} />
						<span class="words">
							<span class="name">{one.name}</span>
							<span class="meta">{one.country}</span>
						</span>
						<Icon name="right" size={16} weight={2.4} />
					</button>
				</li>
			{/each}
		</ul>
	{/if}
	{#if mine.length > 0}
		<h3 class="group">{m.map_own()}</h3>
		<ul class="card">
			{#each mine as spot (spot.key)}{@render row(spot)}{/each}
		</ul>
	{/if}
	{#if others.length > 0}
		<h3 class="group">
			{found
				? m.map_others_found()
				: mapped
					? m.map_others_area()
					: place
						? m.map_others_at({ place: place.name })
						: m.map_others()}
		</h3>
		<ul class="card">
			{#each others as spot (spot.key)}{@render row(spot)}{/each}
		</ul>
	{:else if !found}
		{#if mapped && crowded}<p class="text">{m.map_zoom()}</p>
		{:else if loaded}<p class="text">{m.map_others_none()}</p>
		{:else if !middle && !locating}<p class="text">{m.map_start_hint()}</p>{/if}
	{/if}
	<p class="text">{mapped ? m.map_missing_map() : m.map_missing()}</p>
{/snippet}

{#snippet myLocation()}
	<Button variant="tinted" disabled={locating} onclick={() => void findMe(true)}>
		<Icon name="target" size={20} />
		{locating ? m.location_searching() : m.map_my_location()}
	</Button>
{/snippet}

{#snippet newOne(kind: 'near' | 'name', spot: Spot | null)}
	{#if kind === 'near' && spot}
		<h3 id="{id}-step" tabindex="-1">{m.map_ask_title()}</h3>
		<p class="meta">{m.map_ask_pin()}</p>
		<ul class="card">{@render row(spot)}</ul>
		<div class="buttons">
			<Button onclick={() => void show({ kind: 'name' })}>{m.map_ask_pin_no()}</Button>
			<Button variant="tinted" onclick={() => void show(null)}>{m.action_cancel()}</Button>
		</div>
	{:else}
		<h3 id="{id}-step" tabindex="-1">{m.map_pin_title()}</h3>
		<TextField
			label={m.map_pin_name()}
			bind:value={typedName}
			maxlength={100}
			autocomplete="off"
			enterkeyhint="done"
			hint={m.map_pin_hint()}
			onkeydown={(event) => {
				if (event.key !== 'Enter' || event.isComposing) return;
				event.preventDefault();
				takePin();
			}}
		/>
		<div class="buttons">
			<Button disabled={typedName.trim() === ''} onclick={takePin}>{m.map_take()}</Button>
			<Button variant="tinted" onclick={() => void show(null)}>{m.action_cancel()}</Button>
		</div>
	{/if}
{/snippet}

{#snippet about(kind: 'spot' | 'ask' | 'rename', spot: Spot)}
	{#if kind === 'ask' && spot.close}
		<h3 id="{id}-step" tabindex="-1">{m.map_ask_title()}</h3>
		<p class="meta">{m.map_ask_own()}</p>
		<ul class="card">
			<li>
				<button type="button" class="row" onclick={() => take(spot, spot.close?.name)}>
					<span class="shape own"><Icon name="check" size={16} weight={3} /></span>
					<span class="words">
						<span class="name">{spot.close.name}</span>
						<span class="meta">{m.map_ask_own_yes()}</span>
					</span>
				</button>
			</li>
			<li>
				<button
					type="button"
					class="row"
					onclick={() => take(spot, spot.map ? mapName(spot.map) : undefined)}
				>
					<span class="shape"><Icon name="fuel" size={16} /></span>
					<span class="words">
						<span class="name">{spot.map ? mapName(spot.map) : ''}</span>
						<span class="meta">{m.map_ask_own_no()}</span>
						{#if addressOf(spot.map)}<span class="meta">{addressOf(spot.map)}</span>{/if}
					</span>
				</button>
			</li>
		</ul>
		<div class="buttons">
			<Button variant="tinted" onclick={() => void show(null)}>{m.action_cancel()}</Button>
		</div>
	{:else if kind === 'rename'}
		{const other = $derived(otherMapName(spot))}
		<h3 id="{id}-step" tabindex="-1">{m.map_own_name()}</h3>
		<TextField
			label={m.map_rename_label()}
			bind:value={typedName}
			maxlength={100}
			autocomplete="off"
			enterkeyhint="done"
			hint={m.map_rename_hint()}
			onkeydown={(event) => {
				if (event.key !== 'Enter' || event.isComposing || typedName.trim() === '') return;
				event.preventDefault();
				take(spot, typedName);
			}}
		/>
		{#if other}
			<Button variant="plain" onclick={() => (typedName = other)}>
				{m.map_use_map_name({ name: other })}
			</Button>
		{/if}
		<div class="buttons">
			<Button disabled={typedName.trim() === ''} onclick={() => take(spot, typedName)}>
				{m.map_take()}
			</Button>
			<Button variant="tinted" onclick={() => void show({ kind: 'spot', spot })}>
				{m.action_cancel()}
			</Button>
		</div>
	{:else}
		{const other = $derived(otherMapName(spot))}
		<div class="line">
			<h3 id="{id}-step" tabindex="-1">{spotName(spot)}</h3>
			<button
				type="button"
				class="close give round"
				aria-label={m.action_close()}
				onclick={() => void show(null)}
			>
				<Icon name="close" size={20} weight={2.6} />
			</button>
		</div>
		<div class="facts">
			{#if addressOf(spot.map)}<p class="meta">{addressOf(spot.map)}</p>{/if}
			{#if here}
				<p class="meta">{m.map_away({ distance: distanceText(distanceTo(spot, here)) })}</p>
			{/if}
			{#if spot.station}<p class="meta">{visitsText(spot.station)}</p>{/if}
			{#if other}<p class="meta">{m.map_other_name({ name: other })}</p>{/if}
		</div>
		<div class="buttons">
			<Button onclick={() => take(spot)}>{m.map_take()}</Button>
			{#if spot.map || spot.station?.osm_id}
				<Button variant="tinted" onclick={() => rename(spot)}>
					{spot.station ? m.map_rename() : m.map_own_name()}
				</Button>
			{/if}
		</div>
	{/if}
{/snippet}

<dialog
	bind:this={dialog}
	aria-labelledby="{id}-title"
	oncancel={escape}
	onclose={() => onclose()}
	{@attach outside}
>
	<div class="head">
		<div class="line">
			<h2 id="{id}-title" tabindex="-1" bind:this={title}>{m.map_title()}</h2>
			<button
				type="button"
				class="close give round"
				aria-label={m.action_close()}
				onclick={() => onclose()}
			>
				<Icon name="close" size={20} weight={2.6} />
			</button>
		</div>
		<div class="search">
			<Icon name="search" size={20} />
			<input
				type="search"
				aria-label={m.map_search()}
				placeholder={m.map_search()}
				maxlength={100}
				autocomplete="off"
				enterkeyhint="search"
				bind:value={text}
				oninput={() => void search(TYPING_MS)}
				onkeydown={(event) => {
					if (event.key !== 'Enter' || event.isComposing) return;
					void search(0);
					// The keyboard goes, the results can be seen.
					event.currentTarget.blur();
				}}
			/>
		</div>
		{#if choice}
			<SegmentedControl
				label={m.map_view()}
				quiet
				options={[
					{ value: 'map', label: m.map_view_map() },
					{ value: 'list', label: m.map_view_list() }
				]}
				bind:value={() => view, setView}
			/>
		{/if}
	</div>
	<div class="body">
		{#if mapped && info.tiles && start}
			<div class="under" inert={listed}>
				<MapView
					bind:this={map}
					tiles={info.tiles}
					{spots}
					{here}
					chosen={step && 'spot' in step ? step.spot : null}
					{pin}
					{start}
					onmoved={moved}
					onchoose={(spot) => void choose(spot)}
					onpin={(at) => void newPin(at)}
					onfail={noMap}
				/>
				{#if !step}
					<div class="over">
						{#if message}<Notice>{message}</Notice>{/if}
						{#if crowded}<p class="zoom-in">{m.map_zoom()}</p>{/if}
						<div class="tools">
							<Button
								variant="tinted"
								onclick={() => {
									const at = map?.middle();
									if (at) void newPin(at);
								}}
							>
								<Icon name="pin" size={20} />
								{m.map_set_here()}
							</Button>
							{#if canLocate()}{@render myLocation()}{/if}
						</div>
					</div>
				{/if}
			</div>
		{/if}
		{#if listed}
			<div class="list" inert={step !== null}>{@render list()}</div>
		{:else if asksLive}
			<div class="list">
				<div class="live">
					<h3>{m.map_live_title()}</h3>
					<p>{m.map_live_text()}</p>
					<div class="buttons">
						<Button
							onclick={() => {
								agreeToLive();
								agreed = true;
							}}
						>
							{m.map_live_yes()}
						</Button>
						<Button variant="tinted" onclick={() => setView('list')}>{m.map_live_no()}</Button>
					</div>
				</div>
			</div>
		{/if}
		{#if step}
			<div class="panel" role="group" aria-labelledby="{id}-step" bind:this={panel}>
				{#if step.kind === 'near' || step.kind === 'name'}
					{@render newOne(step.kind, step.kind === 'near' ? step.spot : null)}
				{:else}
					{@render about(step.kind, step.spot)}
				{/if}
			</div>
		{/if}
	</div>
	<p class="credit">
		{#if live && mapped && !listed}<span>{m.map_live_line()}</span>{/if}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
		<a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">
			{m.map_credit()}<span class="visually-hidden">, {m.map_credit_hint()}</span>
		</a>
	</p>
	<p class="visually-hidden" role="status">{announced}</p>
</dialog>

<style>
	dialog {
		position: fixed;
		inset: var(--room-top, 0) 0 auto;
		width: 100%;
		max-width: none;
		height: var(--room, 100dvh);
		max-height: none;
		margin: 0;
		padding: 0;
		border: 0;
		background: var(--glass-sheet-solid);
		color: var(--text);
		overflow: hidden;
		container-type: size;
	}
	dialog[open] {
		display: flex;
		flex-direction: column;
	}
	dialog::backdrop {
		background: var(--scrim, rgb(0 0 0 / 0.45));
	}
	.head {
		display: flex;
		flex: none;
		flex-direction: column;
		gap: var(--space-2);
		padding: calc(var(--space-2) + var(--safe-top)) max(var(--space-4), var(--safe-right))
			var(--space-2) max(var(--space-4), var(--safe-left));
		border-bottom: 1px solid var(--separator);
	}
	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
	}
	h2,
	h3 {
		min-width: 0;
		margin: 0;
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	:is(h2, h3):focus {
		outline: none;
	}
	.close {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--card-sheet);
		cursor: pointer;
	}
	.search {
		position: relative;
		color: var(--text-secondary);
	}
	.search > :global(svg) {
		position: absolute;
		inset: calc(50% - 10px) auto auto var(--space-3);
		pointer-events: none;
	}
	input[type='search'] {
		appearance: none;
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-3) 0 2.5rem;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font-size: var(--input-size);
	}
	input[type='search']::placeholder {
		color: var(--text-secondary);
		opacity: 1;
	}
	input[type='search']:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	.body {
		position: relative;
		flex: 1;
		min-height: 0;
	}
	.under {
		position: absolute;
		inset: 0;
		overflow: hidden;
	}
	/* Over the map, only as large as its buttons: the rest is for the finger. */
	.over {
		position: absolute;
		inset: auto var(--space-3) var(--space-3);
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-2);
		pointer-events: none;
	}
	.over > :global(*) {
		pointer-events: auto;
	}
	.over > :global(.notice) {
		margin: 0;
		background: var(--surface);
	}
	.over :global(button) {
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.3);
	}
	.zoom-in {
		padding: var(--space-1) var(--space-3);
		border-radius: var(--radius-control);
		background: var(--surface);
		font-size: var(--text-footnote);
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.25);
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.live {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		max-width: 32rem;
		margin: var(--space-4) auto;
	}
	.list {
		position: absolute;
		inset: 0;
		background: var(--glass-sheet-solid);
		padding: var(--space-2) max(var(--space-4), var(--safe-right)) var(--space-4)
			max(var(--space-4), var(--safe-left));
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	h3.group {
		margin: var(--space-3) var(--space-1) var(--space-1);
		font-size: var(--text-footnote);
		font-weight: 700;
		letter-spacing: 0;
		color: var(--text-secondary);
	}
	.text {
		margin: var(--space-3) var(--space-1);
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		background: var(--card-sheet);
	}
	li + li {
		border-top: 0.5px solid var(--separator);
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-3);
		border: 0;
		background: none;
		text-align: start;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.row:active {
		background: var(--tint);
	}
	.row:focus-visible {
		outline-offset: -3px;
	}
	.row > :global(svg) {
		flex: none;
		color: var(--text-secondary);
	}
	.words {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.meta {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		overflow-wrap: anywhere;
	}
	/* The vehicle's own ones have the form of a drop, the others that of a sign: not the colour alone. */
	.shape {
		display: grid;
		flex: none;
		place-items: center;
		width: 1.75rem;
		height: 1.75rem;
		border: 2px solid var(--text);
		border-radius: 0.375rem;
		background: var(--surface);
	}
	.shape.own {
		border-color: var(--accent);
		border-radius: 50% 50% 50% 0;
		background: var(--accent);
		color: var(--on-accent);
		transform: rotate(-45deg);
	}
	.shape.own > :global(svg) {
		transform: rotate(45deg);
	}
	.panel {
		position: absolute;
		inset: auto var(--space-2) var(--space-2);
		z-index: 2;
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		max-width: 30rem;
		/* In a low window it goes on over the head, down to a finger's width. */
		max-height: calc(100cqh - 5rem);
		margin-inline: auto;
		padding: var(--space-4);
		border: 1px solid var(--separator);
		border-radius: var(--radius-hero);
		background: var(--glass-sheet-solid);
		box-shadow: 0 10px 30px rgb(0 0 0 / 0.35);
		overflow-y: auto;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.buttons > :global(button) {
		flex: 1 1 9rem;
	}
	.credit {
		display: flex;
		flex: none;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: 0 var(--space-3);
		color: var(--text-secondary);
		padding: 0 max(var(--space-4), var(--safe-right)) var(--safe-bottom)
			max(var(--space-4), var(--safe-left));
		border-top: 1px solid var(--separator);
		font-size: var(--text-caption);
	}
	.credit a {
		display: inline-flex;
		align-items: center;
		min-height: var(--tap);
		color: var(--text-secondary);
	}
	/* The keyboard is open: the room is for the list. */
	:global(dialog.typing) .credit {
		padding-bottom: 0;
	}
	@media (min-width: 700px) and (min-height: 500px) {
		dialog {
			inset: 0;
			width: min(60rem, 100vw - 4rem);
			height: min(50rem, 100dvh - 4rem);
			margin: auto;
			border-radius: var(--radius-sheet);
			box-shadow: var(--shadow-sheet);
		}
		.head {
			padding-top: var(--space-3);
		}
	}
</style>
