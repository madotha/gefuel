<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import { goto, refreshAll, replaceState } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { navigating, page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type MapArea,
		type MapInfo,
		type MapPlace,
		type MapStation,
		type Me,
		type Station,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { canLocate, problemText } from '#lib/history/position.ts';
	import { formatMonth } from '#lib/history/stops.ts';
	import { isHeld, leaveThen } from '#lib/leave.ts';
	import { mayAsk } from '#lib/map/asking.ts';
	import LiveQuestion from '#lib/map/LiveQuestion.svelte';
	import type { Locating } from '#lib/map/locating.svelte.ts';
	import MapView from '#lib/map/MapView.svelte';
	import { Newest } from '#lib/map/newest.ts';
	import OsmCredit from '#lib/map/OsmCredit.svelte';
	import { noMapText, Picture, type NoMap } from '#lib/map/picture.svelte.ts';
	import { StationSearch } from '#lib/map/search.svelte.ts';
	import SearchBox from '#lib/map/SearchBox.svelte';
	import {
		addressOf,
		areaAround,
		byDistance,
		distanceTo,
		lastPlace,
		merge,
		spotName,
		type Point,
		type Spot
	} from '#lib/map/spots.ts';
	import StationRow from '#lib/map/StationRow.svelte';
	import { mapOf, stationsOf, unreachable } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { thisDevice } from '#lib/pwa/device.ts';
	import { reloadFresh } from '#lib/pwa/shell.ts';
	import { pushState } from '#lib/step.ts';
	import { COMPARED, distanceM, distanceText } from '#lib/stops/nearby.ts';
	import { Button, desktop, Icon, Notice, SegmentedControl, Sheet } from '#lib/ui/index.ts';
	import MapApps from './MapApps.svelte';
	import { asked, isMotorwayChoice, matching } from './motorway.ts';
	import {
		boxAround,
		coarseView,
		ENOUGH,
		holds,
		inside,
		isThere,
		nearby,
		ownFirst,
		RINGS_KM,
		ROUGH_M,
		rounded
	} from './point.ts';
	import { remembered } from './remembered.svelte.ts';
	import { appsOf, searchIn } from './routes.ts';
	import StationDetails from './StationDetails.svelte';
	import { awayText, lastPriceText, visitsAndPrice } from './texts.ts';

	/**
	 * Fuel stations around a point: where the device is, or a place that was searched. The vehicle's own ones come first. The list
	 * does everything without the map. Nothing of what is searched or looked at is stored, and the exact location stays here.
	 */
	interface Props {
		me: Me;
		/** Another vehicle needs another instance ({#key}): it has other stations. */
		vehicle: Vehicle;
		offline: boolean;
		locating: Locating;
		/** A place in place of the location. */
		place: MapPlace | null;
	}

	let { me, vehicle, offline, locating, place = $bindable() }: Props = $props();

	const id = $props.id();
	const ROWS = 40;
	const MOVING_MS = 250;
	/** Without a location and without a station so far: Europe. */
	const EUROPE = { at: { lat: '49', lon: '10' }, zoom: 3.5 };
	const ZOOM = { here: 13, last: 12, city: 11, town: 12, village: 13 };

	let info = $state.raw<(MapInfo & { offline: boolean }) | null>(null);
	let own = $state.raw<Station[] | null>(null);
	/** The stations of the map around the point, and how far that went. */
	let around = $state.raw<{
		stations: MapStation[];
		km: number;
		box: MapArea;
		more: boolean;
	} | null>(null);
	let message = $state('');
	let announced = $state('');
	let onlyOwn = $state(false);
	let anchor = $state<HTMLElement>();

	const here = $derived(locating.here);
	/** What the distances count from. */
	const from = $derived<Point | null>(place ?? here);
	const rough = $derived(place === null && (locating.accuracy ?? 0) > ROUGH_M);

	/** The server did not answer just now. */
	let lost = $state(false);
	/** There is no connection: what is on the device has to do. */
	const cut = $derived(offline || lost);
	/** The map's stations can be asked for. */
	const known = $derived(!cut && info !== null && info.stations !== null);
	/** The data says which stations lie on a motorway; before 0.19.0 no server says so. */
	const marked = $derived(info?.stations?.motorway === true);
	const motorway = $derived(marked ? remembered.motorway : 'all');

	const areas = new Newest();
	const views = new Newest();
	const details = new Newest();
	const search = new StationSearch((wanted, cancel) => {
		const near = from ?? lastPlace(own ?? []);
		return api.searchMap(vehicle.id, wanted, near && rounded(near), cancel, asked(motorway));
	});

	// ---- The list ----

	const all = $derived(merge(own ?? [], around?.stations ?? []));
	const spots = $derived(matching(all, motorway));
	const sorted = $derived(from ? byDistance(spots, from) : spots);
	const near = $derived(from ? nearby(sorted, from, around?.km ?? RINGS_KM[0]) : []);
	const mine = $derived(
		from && !onlyOwn && known ? ownFirst(near) : sorted.filter(({ station }) => station)
	);
	const everything = $derived(near.slice(0, ROWS));
	const found = $derived.by(() => {
		const every = search.spots(own ?? []);
		const list = every && matching(every, motorway);
		return list && (from ? byDistance(list, from) : list).slice(0, ROWS);
	});

	const away = (spot: Spot) => (from ? awayText(distanceTo(spot, from), rough) : '');

	async function refused(caught: unknown) {
		const failure = failureOf(caught);
		const target = redirectFor(failure);
		if (target) await goto(resolve(target), { invalidateAll: true });
		else message = failureMessage(failure);
	}

	/** Further and further out, until there are a few. */
	async function lookAround(point: Point) {
		around = null;
		if (!known) return;
		try {
			for (const km of RINGS_KM) {
				const box = boxAround(point, km);
				const answer = await areas.ask((cancel) =>
					api.mapStations(vehicle.id, box, cancel, asked(motorway))
				);
				if (!answer) return;
				if (answer.stations.length >= ENOUGH || km === RINGS_KM.at(-1)) {
					around = { ...answer, km, box };
					return;
				}
			}
		} catch (caught) {
			await refused(caught);
		}
	}

	// Another point: the list is about it from now on, and the map goes there.
	$effect(() => {
		const point = from;
		if (!point) return;
		untrack(() => {
			start = startPlace();
			map?.goTo(start.at, start.zoom);
			void lookAround(point);
		});
	});

	/** The server is asked again: it gives only the nearest 300, and of another choice others. */
	function setMotorway(next: string) {
		if (!isMotorwayChoice(next) || next === remembered.motorway) return;
		remembered.motorway = next;
		message = '';
		if (from) void lookAround(from);
	}
	// Also when newer data with or without marks was loaded meanwhile: `load` asks for the list, and this for the rest.
	$effect(() => {
		void motorway;
		void marked;
		untrack(() => {
			viewed = [];
			if (shown) void moved(shown);
			if (search.searching) void look(0);
		});
	});

	/** `tapped`: on a tap. */
	async function findMe(tapped: boolean) {
		if (locating.busy) return;
		message = '';
		const outcome = await locating.find(tapped);
		if (gone) return;
		if (outcome !== 'found') {
			if (tapped) message = problemText(outcome);
			return;
		}
		// Meanwhile a place was chosen: the location only adds how far that is.
		if (tapped) place = null;
	}

	/** Back to where the user was a moment ago; a new location only on "Update". */
	function backToMe() {
		if (!here) return void findMe(true);
		place = null;
		message = '';
	}

	async function goToPlace(chosen: MapPlace) {
		message = '';
		search.clear();
		place = chosen;
		await tick();
		anchor?.focus();
	}

	async function look(wait: number) {
		message = '';
		try {
			if (!(await search.run(wait))) return;
			await tick();
			const [stations, places] = [found?.length ?? 0, search.found?.places.length ?? 0];
			announced =
				stations + places === 0
					? m.map_found_none()
					: m.map_found({ stations: String(stations), places: String(places) });
		} catch (caught) {
			await refused(caught);
		}
	}

	/** What the page stands on: the vehicle's stations, and what the server has. */
	async function load() {
		message = '';
		const user = me.id;
		const [stations, map] = await Promise.allSettled([
			stationsOf(user, vehicle.id, '', COMPARED),
			mapOf(user)
		]);
		if (gone) return;
		if (stations.status === 'fulfilled') own = stations.value;
		else own ??= [];
		if (map.status === 'fulfilled') {
			info = map.value;
			lost = map.value.offline;
		} else lost = unreachable(failureOf(map.reason));
		const failed = [stations, map].find((one) => one.status === 'rejected');
		// Without a connection the notice about that says enough.
		if (failed && !cut) await refused(failed.reason);
		start ??= startPlace();
		if (from) void lookAround(from);
	}
	function startPlace() {
		if (place) return { at: place, zoom: ZOOM[place.kind] };
		// Not exactly on the user: what the map loads goes by its middle and its edges, and would give the location away.
		if (here) return { at: rounded(here), zoom: ZOOM.here };
		const last = lastPlace(own ?? []);
		return last ? { at: last, zoom: ZOOM.last } : EUROPE;
	}

	let gone = false;
	// Also when the connection is back, or lost.
	$effect(() => {
		void offline;
		untrack(() => void load());
	});
	onMount(() => {
		if (!here && canLocate() && mayAsk()) void findMe(false);
		void dropOldStep();
	});
	onDestroy(() => {
		gone = true;
		for (const requests of [areas, views, details, search]) requests.stop();
	});

	/** Back in the app after a while: stations that were still being loaded may be there. */
	function comeBack() {
		if (document.visibilityState === 'visible' && (lost || info?.stations === null)) void load();
	}
	onPullRefresh(async () => {
		await load();
		// Like "Update": where the device is now. Not over a place that was chosen.
		if (here && place === null) await findMe(true);
	});
	/** With the account's data from the device everything is asked for again, and this loads by itself. */
	const retry = () => (offline ? refreshAll() : load());

	// ---- The map ----

	const picture = new Picture(() => (cut ? null : info));
	let map = $state<MapView>();
	let start = $state.raw<{ at: Point; zoom: number } | null>(null);
	/** What the map shows beyond the list. */
	let viewed = $state.raw<MapStation[]>([]);
	let crowded = $state(false);
	/** "List only", on the desktop until the map is wanted again. */
	let declined = $state(false);
	const both = $derived(desktop.current && picture.choice && !declined);
	const view = $derived(picture.choice ? remembered.view : 'list');
	const mapShown = $derived(picture.choice && (both || (view === 'map' && !search.searching)));
	const pins = $derived.by(() => {
		const listed = around?.stations ?? [];
		const there = new Set(listed.map(({ osm_id }) => osm_id));
		return matching(
			merge(own ?? [], [...listed, ...viewed.filter(({ osm_id }) => !there.has(osm_id))]),
			motorway
		);
	});

	function setView(next: string) {
		remembered.view = next === 'map' ? 'map' : 'list';
		declined = remembered.view === 'list';
		if (remembered.view === 'map') tryMap();
	}
	function tryMap() {
		picture.again();
		start = startPlace();
	}

	function noMap(why: NoMap) {
		picture.failed = why;
		// Else the map's place says it.
		if (!picture.choice) message = noMapText(why);
	}

	/** What the map shows, and whether its stations are there. */
	let shown = $state.raw<MapArea | null>(null);
	let settled = $state(false);
	const bare = $derived(
		motorway !== 'all' &&
			settled &&
			!crowded &&
			shown !== null &&
			!pins.some(({ at }) => shown && holds(shown, at))
	);
	async function moved(area: MapArea | null) {
		shown = area;
		settled = false;
		const box = area && coarseView(area);
		if (!box) {
			views.stop();
			viewed = [];
			crowded = true;
			return;
		}
		// The list knows them already.
		if (area && around && !around.more && inside(area, around.box)) {
			views.stop();
			viewed = [];
			crowded = false;
			settled = true;
			return;
		}
		if (!known) return;
		try {
			const answer = await views.ask(
				(cancel) => api.mapStations(vehicle.id, box, cancel, asked(motorway)),
				MOVING_MS
			);
			if (!answer) return;
			viewed = answer.stations;
			crowded = answer.more;
			settled = true;
		} catch (caught) {
			await refused(caught);
		}
	}

	// ---- One station ----

	let chosen = $state.raw<Spot | null>(null);
	let opener = $state.raw<HTMLElement | null>(null);
	const step = $derived(page.state.finder);
	const open = $derived(step !== undefined && chosen !== null);
	/** On the desktop it lies on the map; without one it is a sheet like on the phone. */
	const onMap = $derived(both && picture.ready);
	let panel = $state<HTMLElement>();

	/** Come back to this page: what was open on it is not known any more, so its step goes. */
	async function dropOldStep() {
		if (page.state.finder === undefined) return;
		await navigating.complete?.catch(() => undefined);
		await tick();
		if (gone || chosen || page.state.finder === undefined) return;
		replaceState('', { ...$state.snapshot(page.state), finder: undefined });
	}

	/** A form beside the page closes first: a step on top of it would keep it open. */
	function onTop(finder: 'station' | 'apps', then = () => {}) {
		const push = () => void pushState('', { ...page.state, finder }).then(then);
		if (page.state.addStop && isHeld()) leaveThen(push);
		else push();
	}

	async function choose(spot: Spot, by: HTMLElement | null) {
		opener = by;
		chosen = spot;
		if (step === undefined) await new Promise<void>((done) => onTop('station', done));
		await tick();
		if (onMap) panel?.querySelector('h2')?.focus({ preventScroll: true });
		if (spot.map || !known) return;
		// An own station from elsewhere: what the map knows of it comes after it.
		try {
			const answer = await details.ask((cancel) =>
				api.mapStations(vehicle.id, areaAround(spot.at, 0.2), cancel)
			);
			const more =
				answer && merge(own ?? [], answer.stations).find(({ station }) => station === spot.station);
			if (more && chosen === spot) chosen = more;
		} catch {
			// It is there without that.
		}
	}

	let closing = false;
	/** One step back; with a form over the page that one closes first. */
	function close() {
		if (closing || step === undefined) return;
		const back = () => {
			closing = true;
			addEventListener('popstate', () => setTimeout(() => (closing = false)), { once: true });
			history.back();
		};
		if (page.state.addStop && isHeld()) leaveThen(back);
		else back();
	}
	// The sheet gives the focus back itself.
	let wasOnMap = false;
	$effect(() => {
		if (open) wasOnMap = onMap;
		else if (wasOnMap) {
			wasOnMap = false;
			untrack(() => {
				if (opener?.isConnected) opener.focus({ preventScroll: true });
			});
		}
	});

	const word = $derived(
		place ? m.finder_search_words_at({ place: place.name }) : m.finder_search_words()
	);
	const app = $derived(remembered.app ?? appsOf(thisDevice())[0]);

	const distanceWords = $derived.by(() => {
		if (!chosen || !from) return '';
		const distance = away(chosen);
		return place
			? m.finder_from_place({ distance, place: place.name })
			: m.finder_from_you({ distance });
	});
</script>

<svelte:document onvisibilitychange={comeBack} />
<svelte:window
	ononline={comeBack}
	onkeydown={(event) => {
		if (event.key !== 'Escape' || event.defaultPrevented || !open || !onMap) return;
		if (document.querySelector('dialog[open]')) return;
		event.preventDefault();
		close();
	}}
/>

{#snippet row(spot: Spot)}
	<StationRow
		kind={spot.station ? 'own' : 'other'}
		name={spotName(spot)}
		lines={[
			spot.station
				? from
					? lastPriceText(spot.station)
					: visitsAndPrice(spot.station)
				: addressOf(spot.map)
		]}
		end={away(spot)}
		current={both && open && chosen?.key === spot.key}
		onclick={(event) => void choose(spot, event.currentTarget)}
	/>
{/snippet}

{#snippet group(title: string, list: Spot[])}
	<section>
		<h2 class="group">{title}</h2>
		<ul class="card">
			{#each list as spot (spot.key)}{@render row(spot)}{/each}
		</ul>
	</section>
{/snippet}

{#snippet myLocation()}
	<Button variant="tinted" disabled={locating.busy} onclick={() => void findMe(true)}>
		<Icon name="target" size={20} />
		{locating.busy ? m.location_searching() : m.map_my_location()}
	</Button>
{/snippet}

{#snippet point()}
	{#if from}
		<div class="anchor">
			<p tabindex="-1" bind:this={anchor}>
				{#if place}
					<strong>{m.finder_at({ place: place.name })}</strong>
					{#if here}· {m.map_away({ distance: distanceText(distanceM(place, here)) })}{/if}
				{:else}
					<strong>{m.finder_here()}</strong>
					{#if rough}
						· {m.finder_rough({ distance: distanceText(locating.accuracy ?? 0) })}
					{/if}
				{/if}
			</p>
			{#if canLocate()}
				<Button
					variant="tinted"
					disabled={locating.busy}
					onclick={() => (place ? backToMe() : void findMe(true))}
				>
					<Icon name="target" size={18} />
					{locating.busy ? m.location_searching() : place ? m.finder_to_me() : m.finder_again()}
				</Button>
			{/if}
		</div>
	{:else if locating.busy}
		<p class="quiet" role="status">{m.location_searching()}</p>
	{:else}
		<section class="card without">
			<h2>{m.finder_without()}</h2>
			<p>{canLocate() ? m.finder_without_text() : m.finder_without_https()}</p>
			{#if canLocate()}{@render myLocation()}{/if}
		</section>
	{/if}
{/snippet}

{#snippet noMatch()}
	<section class="card without">
		<h2>{m.finder_motorway_none()}</h2>
		<p>
			{motorway === 'on' ? m.finder_motorway_none_on() : m.finder_motorway_none_off()}
		</p>
		<Button variant="tinted" onclick={() => setMotorway('all')}>
			{m.finder_motorway_show_all()}
		</Button>
	</section>
{/snippet}

{#snippet results(stations: Spot[], places: MapPlace[])}
	{#if stations.length + places.length === 0 && motorway === 'all'}
		<p class="quiet">{m.map_found_none()}</p>
	{/if}
	{#if places.length > 0}
		<section>
			<h2 class="group">{m.map_places()}</h2>
			<ul class="card">
				{#each places as one (`${one.name}|${one.lat}|${one.lon}`)}
					<StationRow
						kind="place"
						name={one.name}
						lines={[one.country]}
						onclick={() => void goToPlace(one)}
					/>
				{/each}
			</ul>
		</section>
	{/if}
	{#if stations.length > 0}
		{@render group(m.map_others_found(), stations)}
	{:else if motorway !== 'all'}
		{@render noMatch()}
	{/if}
{/snippet}

{#snippet list()}
	{#if found}
		{@render results(found, search.found?.places ?? [])}
	{:else if own !== null}
		{#if from && known && all.some(({ station }) => station)}
			<label class="only">
				<input type="checkbox" bind:checked={onlyOwn} />
				<span>{m.finder_only_own()}</span>
			</label>
		{/if}
		{#if mine.length > 0}
			{@render group(
				!from
					? m.finder_own_by_visits()
					: onlyOwn || !known
						? m.map_own()
						: place
							? m.finder_own_at({ place: place.name })
							: m.finder_own_near(),
				mine
			)}
		{:else if motorway !== 'all' && all.some(({ station }) => station) && (onlyOwn || !from || !known)}
			{@render noMatch()}
		{:else if !from || !known}
			<p class="quiet">{m.finder_own_none({ vehicle: vehicle.name })}</p>
		{/if}
		{#if from && !onlyOwn && known}
			{#if around === null}
				{#if !message}<p class="quiet" role="status">{m.finder_loading()}</p>{/if}
			{:else if around.stations.length === 0 && motorway !== 'all'}
				{@render noMatch()}
			{:else if around.stations.length === 0}
				<section class="card without">
					<h2>{m.finder_none_here()}</h2>
					<p>{m.finder_none_here_text()}</p>
					<Button variant="tinted" href={searchIn(app, word)} external={m.finder_opens_app()}>
						<Icon name="map" size={20} />
						{m.finder_search_in_app()}
					</Button>
				</section>
			{:else}
				{@render group(
					motorway === 'all'
						? place
							? m.finder_all_at({ place: place.name })
							: m.finder_all()
						: place
							? m.finder_by_distance_at({ place: place.name })
							: m.finder_by_distance(),
					everything
				)}
			{/if}
		{/if}
	{:else}
		<p class="quiet" role="status">{m.finder_loading()}</p>
	{/if}
{/snippet}

{#snippet about(spot: Spot)}
	<StationDetails
		{me}
		{vehicle}
		{spot}
		away={distanceWords}
		there={isThere(spot, here, locating.accuracy)}
		onapps={() => onTop('apps')}
	/>
{/snippet}

<div class={['finder', { both, marked, hinted: motorway !== 'all' }]}>
	<div class="side">
		{#if cut}
			<Notice tone="info">{m.finder_offline()}</Notice>
			<div><Button variant="tinted" onclick={() => void retry()}>{m.action_retry()}</Button></div>
		{:else if info !== null && info.stations === null}
			<Notice tone="info">{m.finder_not_loaded()}</Notice>
		{:else}
			<SearchBox bind:text={search.text} onsearch={(wait) => void look(wait)} />
		{/if}
		{#if marked}
			<div>
				<SegmentedControl
					label={m.finder_motorway()}
					quiet
					tight
					options={[
						{ value: 'all', label: m.finder_motorway_all() },
						{ value: 'on', label: m.finder_motorway_on() },
						{ value: 'off', label: m.finder_motorway_off() }
					]}
					bind:value={() => motorway, setMotorway}
				/>
				{#if motorway !== 'all'}<p class="hint">{m.finder_motorway_hint()}</p>{/if}
			</div>
		{/if}
		{#if picture.choice && !both}
			<SegmentedControl
				label={m.map_view()}
				quiet
				options={[
					{ value: 'list', label: m.map_view_list() },
					{ value: 'map', label: m.map_view_map() }
				]}
				bind:value={() => view, setView}
			/>
		{/if}
		{#if message}<Notice>{message}</Notice>{/if}
		{#if picture.failed === 'blocked'}
			<Button variant="tinted" onclick={() => void reloadFresh()}>{m.map_reload()}</Button>
		{/if}
		{#if !search.searching}{@render point()}{/if}
		{#if both || !mapShown}
			{@render list()}
			<p class="note">
				{#if from}<span>{m.finder_crow()}</span>{/if}
				<OsmCredit />
				{#if info?.stations}
					<span>{m.finder_data_of({ month: formatMonth(info.stations.date.slice(0, 7)) })}</span>
				{/if}
			</p>
		{/if}
	</div>

	{#if mapShown}
		<div class="map">
			{#if picture.asks}
				<div class="question">
					<LiveQuestion onagree={() => picture.agree()} onlist={() => setView('list')} />
				</div>
			{:else if picture.ready && info?.tiles && start}
				<MapView
					bind:this={map}
					tiles={info.tiles}
					spots={pins}
					{here}
					ring={place}
					chosen={open ? chosen : null}
					{start}
					covered={onMap ? 'right' : 'below'}
					onmoved={(area) => void moved(area)}
					onchoose={(spot) => void choose(spot, null)}
					onfail={noMap}
				/>
				{#if crowded}
					<p class="zoom-in">{m.map_zoom()}</p>
				{:else if bare}
					<p class="zoom-in">
						{motorway === 'on' ? m.finder_motorway_none_on_map() : m.finder_motorway_none_off_map()}
					</p>
				{/if}
				{#if open && onMap && chosen}
					<div class="panel" role="group" aria-labelledby="{id}-panel" bind:this={panel}>
						<div class="line">
							<h2 id="{id}-panel" tabindex="-1">{spotName(chosen)}</h2>
							<button
								type="button"
								class="close give round"
								aria-label={m.action_close()}
								onclick={close}
							>
								<Icon name="close" size={20} weight={2.6} />
							</button>
						</div>
						{@render about(chosen)}
					</div>
				{/if}
			{:else if picture.failed}
				<div class="question">
					<p>{m.finder_map_gone()}</p>
					<Button variant="tinted" onclick={tryMap}>{m.action_retry()}</Button>
				</div>
			{/if}
		</div>
		<p class="credit">
			{#if picture.live && picture.ready}<span>{m.map_live_line()}</span>{/if}
			<OsmCredit />
		</p>
	{/if}
</div>
<p class="visually-hidden" role="status">{announced}</p>

<Sheet
	open={open && !onMap}
	beside
	title={chosen ? spotName(chosen) : ''}
	closeLabel={m.action_close()}
	returnFocus={opener}
	onclose={close}
>
	{#if chosen}{@render about(chosen)}{/if}
</Sheet>
{#if chosen}
	<MapApps open={open && step === 'apps'} at={chosen.at} onclose={close} />
{/if}

<style>
	.finder,
	.side {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		min-width: 0;
	}
	.side > :global(.notice) {
		margin: 0;
	}
	.anchor {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-1) var(--space-3);
		padding-inline: var(--space-1);
	}
	.anchor p {
		flex: 1 1 8rem;
		min-width: 0;
		color: var(--text-secondary);
		font-size: var(--text-callout);
		overflow-wrap: anywhere;
	}
	.anchor p:focus {
		outline: none;
	}
	strong {
		color: var(--text);
	}
	.without {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-2);
		padding: var(--space-4);
	}
	.without h2,
	.line h2 {
		min-width: 0;
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.line h2:focus {
		outline: none;
	}
	.without p {
		color: var(--text-secondary);
		font-size: var(--text-callout);
	}
	.group {
		margin: var(--space-2) var(--space-1);
		font-size: var(--text-callout);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	.hint {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.quiet {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.only {
		position: relative;
		display: inline-flex;
		align-items: center;
		align-self: flex-start;
		min-height: var(--tap);
		padding: 0.25rem 0.875rem;
		border: 1px solid var(--outline);
		border-radius: min(var(--radius-pill), 1.75rem);
		font-size: var(--text-callout);
		font-weight: 600;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.only input {
		position: absolute;
		inset: 0;
		margin: 0;
		opacity: 0;
		cursor: pointer;
	}
	/* Filled and with a thicker edge, for eyes that do not see the colour. */
	.only:has(input:checked) {
		border-color: var(--accent-text);
		background: var(--tint);
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1px var(--accent-text);
		font-weight: 700;
	}
	.only:has(input:focus-visible) {
		outline: 3px solid var(--focus);
		outline-offset: 1px;
	}
	.note,
	.credit {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0 var(--space-2);
		padding-inline: var(--space-1);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	/* The room the choice about the motorway takes above the map. */
	.marked {
		--choice: 4.25rem;
	}
	.marked.hinted {
		--choice: 6.75rem;
	}
	.map {
		position: relative;
		/* The line that credits OpenStreetMap stays in view above the tab bar. */
		height: max(
			18rem,
			calc(100dvh - 28rem - var(--choice, 0rem) - var(--safe-top) - var(--safe-bottom))
		);
		border: 1px solid var(--separator);
		border-radius: var(--radius);
		background: var(--surface);
		overflow: hidden;
	}
	.question {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--space-3);
		height: 100%;
		padding: var(--space-4);
		overflow-y: auto;
	}
	.zoom-in {
		position: absolute;
		inset: auto auto var(--space-3) var(--space-3);
		padding: var(--space-1) var(--space-3);
		border-radius: var(--radius-control);
		background: var(--surface);
		font-size: var(--text-footnote);
		box-shadow: 0 2px 8px rgb(0 0 0 / 0.25);
		pointer-events: none;
	}
	.panel {
		position: absolute;
		inset: var(--space-3) var(--space-3) auto auto;
		z-index: 2;
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		width: min(21rem, 100% - 2 * var(--space-3));
		max-height: calc(100% - 2 * var(--space-3));
		padding: var(--space-4);
		border: 1px solid var(--separator);
		border-radius: var(--radius-hero);
		background: var(--glass-sheet-solid);
		box-shadow: 0 10px 30px rgb(0 0 0 / 0.35);
		overflow-y: auto;
	}
	.line {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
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
		color: var(--text);
		cursor: pointer;
	}
	@media (min-width: 1100px) {
		.finder:not(.both) {
			max-width: var(--content-max);
		}
	}
	/* The desktop: the list at the left, the map stays in view at the right. */
	.both {
		display: grid;
		grid-template-columns: 23.25rem minmax(0, 1fr);
		grid-template-rows: auto 1fr;
		gap: 0 1.125rem;
	}
	.both .side {
		grid-row: 1 / span 2;
	}
	.both .map {
		position: sticky;
		top: var(--space-4);
		height: max(24rem, calc(100dvh - 10rem));
	}
</style>
