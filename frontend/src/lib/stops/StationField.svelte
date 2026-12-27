<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import type { MapInfo, Station } from '#lib/api/client.ts';
	import StationMap from '#lib/map/StationMap.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { mapOf, stationsOf } from '#lib/offline/cache.ts';
	import { problemText } from '#lib/history/position.ts';
	import { Button, Icon, TextField } from '#lib/ui/index.ts';
	import { topEdge } from '#lib/ui/keyboard.ts';
	import { distanceText, judge } from './nearby.ts';
	import type { Nearby } from './nearby.svelte.ts';
	import {
		countText,
		nameKey,
		pick,
		SUGGESTIONS,
		typeName,
		visitsText,
		type StationValues
	} from './stations.ts';

	/**
	 * The station's name as a combobox: the most visited stations of the vehicle stand below it as soon as it is reached,
	 * typing narrows them down, and one tap takes over the name and its place. Without an answer from the server it is a
	 * plain text field. With `nearby` a button stands above the list: it asks for the location and shows the stations by
	 * distance instead, and a name typed after that gets the phone's place. A second button opens the map, for stations the
	 * vehicle was never at.
	 */
	interface Props {
		vehicleId: string;
		name: string;
		/** The coordinates that belong to the name, as decimal strings; both or neither. */
		lat: string;
		lon: string;
		/** The station of OpenStreetMap, when it was taken over from the map. */
		osmId: string;
		/**
		 * The coordinates may be the stop's own (a stored one, or the device's location, as when editing), not only a
		 * station's: only a picked station's place goes with its name. Else every place is a station's.
		 */
		own?: boolean;
		/** The search for stations nearby; left out, there is none (editing). */
		nearby?: Nearby;
		/** The stop's time as typed: the phone's place counts only for a stop from about now. */
		occurredAt?: string;
		error?: string;
	}

	let {
		vehicleId,
		name = $bindable(),
		lat = $bindable(),
		lon = $bindable(),
		osmId = $bindable(),
		own = false,
		nearby,
		occurredAt = '',
		error
	}: Props = $props();

	const id = $props.id();
	let found = $state.raw<Station[]>([]);
	let open = $state(false);
	let active = $state(-1);
	let announced = $state('');
	let wrapper: HTMLDivElement;
	let panel = $state<HTMLDivElement>();
	let answered = 0;
	/** The height of the footer, so the list scrolls to stand above it. */
	let clearance = $state(0);
	let typing: ReturnType<typeof setTimeout> | undefined;
	let leaving: ReturnType<typeof setTimeout> | undefined;

	/** What the list shows: the answer of "Nearby", else the most visited or what fits the typed name. */
	const near = $derived(nearby?.result?.stations);
	const stations = $derived(near ? near.map(({ station }) => station) : found);
	const shown = $derived(open && stations.length > 0);
	/** The coordinates are the phone's. */
	const phones = $derived(lat !== '' && lon !== '' && (nearby?.holds(lat, lon) ?? false));
	/** The button; not needed any more once the phone's place goes with the name. */
	const button = $derived(open && !phones && (nearby?.offered ?? false));
	/** What the map can show; null: not known, or there is nothing. */
	let map = $state.raw<(MapInfo & { offline: boolean }) | null>(null);
	const onMap = $derived(page.state.stationMap === id);
	const popup = $derived(shown || button || (open && map !== null));
	const verdict = $derived(nearby?.place ? judge(nearby.place, occurredAt) : null);
	const hint = $derived.by(() => {
		if (lat && lon) return phones || !popup ? m.station_pin() : undefined;
		if (name.trim() === '' || verdict === null || verdict === 'ok') return undefined;
		return verdict === 'time'
			? m.station_nearby_only_name_time()
			: m.station_nearby_only_name_inexact();
	});
	const input = () => wrapper.querySelector('input');

	// Where the coordinates came from: they stay while the name is still that station's.
	let pinnedAs: string | null = null;
	let pinnedAt = '';
	$effect(() => {
		const at = lat && lon ? `${lat} ${lon}` : '';
		untrack(() => {
			if (at === '') {
				pinnedAs = null;
				pinnedAt = '';
			} else if (at !== pinnedAt) {
				// Not picked now: from a draft (a picked one), or from a stored stop or the device's location.
				pinnedAs = own || nearby?.holds(lat, lon) ? null : nameKey(name);
				pinnedAt = at;
			}
		});
	});

	/** A finger on the list: until it lets go nothing there changes or moves, or its tap would hit something else, or nothing. */
	let pressed: { gone: Promise<void>; end: () => void } | null = null;
	function press() {
		if (pressed) return;
		let end = () => {};
		const gone = new Promise<void>((done) => (end = done));
		pressed = { gone, end };
	}
	function released() {
		const last = pressed;
		if (!last) return;
		// The click comes right after.
		setTimeout(() => {
			pressed = null;
			last.end();
		});
	}

	const keyOf = ({ name, lat, lon }: Station) => `${name}|${lat}|${lon}`;

	async function load(query: string) {
		const mine = ++answered;
		// The keys may be quicker than the answer: what is marked by then stays marked.
		let before: Station | undefined;
		try {
			const answer = await stationsOf(page.data.me?.id, vehicleId, query, SUGGESTIONS);
			await pressed?.gone;
			if (mine !== answered) return;
			before = found[active];
			found = answer;
		} catch {
			if (mine !== answered) return;
			found = [];
		}
		// The stations nearby are on the screen meanwhile.
		if (nearby?.result) return;
		const marked = before && keyOf(before);
		active = marked ? found.findIndex((station) => keyOf(station) === marked) : -1;
		if (shown && !nearby?.problem) announced = countText(found.length);
		if (popup) await reveal();
	}

	async function loadMap() {
		try {
			const info = await mapOf(page.data.me?.id);
			await pressed?.gone;
			map = info.tiles || info.stations ? info : null;
		} catch {
			map = null;
		}
		if (open && map) await reveal();
	}

	/** The phone's place goes with a typed name, or not (any more): the name, the time or the location changed. */
	function follow() {
		const place = nearby?.place;
		if (!place) return;
		if (phones && verdict !== 'ok') {
			lat = '';
			lon = '';
			osmId = '';
			announced = m.station_nearby_only_name();
		} else if (!lat && name.trim() !== '' && verdict === 'ok') {
			lat = place.lat;
			lon = place.lon;
			osmId = '';
			announced = m.station_pin();
		}
	}

	// Only when the time changes: a restored stop that was sent before is sent again as it was.
	let judgedAt = untrack(() => occurredAt);
	$effect(() => {
		if (occurredAt === judgedAt) return;
		judgedAt = occurredAt;
		untrack(follow);
	});

	async function search() {
		if (!nearby || nearby.searching) return;
		// The keys work in the field, and the button goes once it is not needed.
		focusQuietly();
		const before = name;
		announced = m.location_searching();
		if (!(await nearby.search(vehicleId))) return;
		active = -1;
		follow();
		if (!open) return;
		const { problem, result } = nearby;
		if (!problem && !result && !wrapper.contains(document.activeElement)) {
			// Something was typed meanwhile, and the field was left.
			close();
			return;
		}
		if (problem) {
			announced = problemText(problem);
			if (name === before) void load('');
		}
		if (result) announced = phones ? `${resultText()} ${m.station_pin()}` : resultText();
		await reveal();
	}

	/** The answer of "Nearby" for a screen reader; the same is on the screen. */
	function resultText(): string {
		const count = near?.length ?? 0;
		if (count === 1) return m.station_nearby_count_one();
		if (count > 1) return m.station_nearby_count({ count: String(count) });
		return emptyText();
	}
	function emptyText(): string {
		const text = nearby?.result?.failed ? m.station_nearby_failed() : m.station_nearby_none();
		return phones ? text : `${text} ${typeText()}`;
	}
	function typeText(): string {
		if (verdict === 'inexact') return m.station_nearby_inexact();
		if (verdict === 'time') return m.station_nearby_time();
		return near?.length ? m.station_nearby_other() : m.station_nearby_type();
	}

	/** The phone's place is not to be saved: it is forgotten, the name stays. */
	function unpin() {
		const focused = wrapper.contains(document.activeElement);
		nearby?.forget();
		lat = '';
		lon = '';
		osmId = '';
		announced = m.station_nearby_only_name();
		// The button is gone: whoever used it with the keyboard goes on in the field.
		if (focused) focusQuietly();
	}

	/** Into the field without opening the list. */
	let quiet = false;
	function focusQuietly() {
		quiet = true;
		input()?.focus({ preventScroll: true });
		quiet = false;
	}

	/** Below the footer's top edge nothing can be read: the list stands above it, and the field stays in view. */
	async function reveal() {
		await pressed?.gone;
		await tick();
		const footer = document.querySelector<HTMLElement>('.footer');
		clearance = footer ? footer.offsetHeight + 8 : 0;
		await tick();
		intoView();
		// WebKit forgets a scroll position that is set while the page still grows: once more when it is drawn.
		requestAnimationFrame(() => {
			if (!pressed) intoView();
		});
	}

	function intoView() {
		if (!open || !panel) return;
		panel.scrollIntoView({ block: 'nearest' });
		// A list taller than the room: its start with the field counts more than its end, which scrolls into view.
		if (wrapper.getBoundingClientRect().top < topEdge(wrapper))
			wrapper.scrollIntoView({ block: 'start' });
	}

	// Another vehicle has other stations.
	$effect(() => {
		void vehicleId;
		untrack(() => {
			answered += 1;
			found = [];
			active = -1;
			if (open) void load('');
		});
	});

	function reached() {
		clearTimeout(leaving);
		if (open || quiet) return;
		open = true;
		// The most visited, whatever is in the field: to change a station is to choose another one.
		void load('');
		void loadMap();
		// An answer of "Nearby" that came while the list was closed.
		if (nearby?.result) {
			announced = resultText();
			void reveal();
		}
	}

	function left(event: FocusEvent) {
		if (event.relatedTarget instanceof Node && wrapper.contains(event.relatedTarget)) return;
		// A tap on a suggestion may blur the field a moment before it clicks.
		leaving = setTimeout(() => {
			// The browser's question for the location may take the focus: the list waits for the answer.
			const at = document.activeElement;
			if (nearby?.searching && (at === null || at === document.body || wrapper.contains(at)))
				return;
			close();
		}, 150);
	}

	/** A tap elsewhere while the list is open without the focus (after the browser's question). */
	function elsewhere(event: PointerEvent) {
		if (!open || wrapper.contains(document.activeElement)) return;
		if (event.target instanceof Node && wrapper.contains(event.target)) return;
		// After the click: closing moves the page.
		leaving = setTimeout(close, 150);
	}

	function close() {
		clearTimeout(typing);
		open = false;
		active = -1;
		answered += 1;
		nearby?.seen();
	}

	function typed(event: Event & { currentTarget: HTMLInputElement }) {
		const next = typeName(
			{ station_name: name, station_lat: lat, station_lon: lon, station_osm_id: osmId },
			event.currentTarget.value,
			pinnedAs
		);
		name = next.station_name;
		lat = next.station_lat;
		lon = next.station_lon;
		osmId = next.station_osm_id;
		nearby?.typed();
		follow();
		active = -1;
		// It opens with what is known: to its place at once, not only with the answer.
		if (!open && stations.length > 0) void reveal();
		open = true;
		clearTimeout(typing);
		typing = setTimeout(() => void load(name), 150);
	}

	function choose(next: StationValues) {
		// Its own place counts, not the phone's, also when the phone is still looking.
		nearby?.forget();
		name = next.station_name;
		lat = next.station_lat;
		lon = next.station_lon;
		osmId = next.station_osm_id;
		pinnedAs = nameKey(name);
		pinnedAt = lat && lon ? `${lat} ${lon}` : '';
		close();
		announced = m.station_picked({ name });
		const field = input();
		field?.focus({ preventScroll: true });
		// The form takes what was typed at a change.
		field?.dispatchEvent(new Event('change', { bubbles: true }));
	}

	/** A step in the browser's history, so "Back" closes the map and not the form. */
	function openMap() {
		close();
		pushState('', { ...page.state, stationMap: id });
	}

	let closing = false;
	function closeMap(station: StationValues | null) {
		// Escape and a tap at the same time must not go back twice.
		if (closing || !onMap) return;
		closing = true;
		addEventListener(
			'popstate',
			() =>
				setTimeout(() => {
					closing = false;
					if (station) choose(station);
					else focusQuietly();
				}),
			{ once: true }
		);
		history.back();
	}

	function keys(event: KeyboardEvent) {
		if (event.isComposing) return;
		if (event.key === 'Escape' && open) {
			event.preventDefault();
			event.stopPropagation();
			close();
		} else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			if (stations.length === 0) return;
			event.preventDefault();
			if (!open) {
				open = true;
				active = event.key === 'ArrowDown' ? 0 : stations.length - 1;
				void reveal();
				return;
			}
			const last = stations.length - 1;
			active =
				event.key === 'ArrowDown'
					? active >= last
						? 0
						: active + 1
					: active <= 0
						? last
						: active - 1;
		} else if (event.key === 'Enter' && shown && active >= 0) {
			event.preventDefault();
			event.stopPropagation();
			choose(pick(stations[active]));
		}
	}

	/** On the button above the list: back into the field, where the keys for the list are. */
	function buttonKeys(event: KeyboardEvent) {
		if (!['Escape', 'ArrowDown', 'ArrowUp'].includes(event.key)) return;
		focusQuietly();
		keys(event);
	}

	const selected = (station: Station) =>
		nameKey(name) === nameKey(station.name) &&
		(station.lat ?? '') === lat &&
		(station.lon ?? '') === lon;
</script>

<svelte:window
	onpointerup={(event) => {
		released();
		elsewhere(event);
	}}
	onpointercancel={released}
/>

<div class="station" bind:this={wrapper} onfocusin={() => clearTimeout(leaving)} onfocusout={left}>
	<TextField
		label={m.stop_station()}
		value={name}
		maxlength={100}
		autocomplete="off"
		enterkeyhint="done"
		{hint}
		{error}
		role="combobox"
		aria-autocomplete="list"
		aria-expanded={shown}
		aria-controls={shown ? `${id}-list` : undefined}
		aria-activedescendant={shown && active >= 0 ? `${id}-option-${active}` : undefined}
		onfocus={reached}
		onclick={reached}
		oninput={typed}
		onkeydown={keys}
	/>
	{#if phones}
		<div class="remove">
			<Button variant="tinted" onmousedown={(event) => event.preventDefault()} onclick={unpin}>
				{m.station_nearby_remove()}
			</Button>
		</div>
	{/if}
	{#if popup}
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div
			class="panel"
			style:scroll-margin-bottom="{clearance}px"
			bind:this={panel}
			onpointerdown={press}
		>
			{#if button}
				<!-- Not an option of the list: a button before it, reached with Tab. A tap leaves the focus in the field. -->
				<button
					type="button"
					class="nearby"
					aria-disabled={nearby?.searching}
					onmousedown={(event) => event.preventDefault()}
					onkeydown={buttonKeys}
					onclick={search}
				>
					<Icon name="pin" size={20} />
					{nearby?.searching ? m.location_searching() : m.station_nearby()}
				</button>
				{#if nearby?.problem}<p class="text">{problemText(nearby.problem)}</p>{/if}
			{/if}
			{#if map?.offline}
				<p class="text">{m.map_offline()}</p>
			{:else if map}
				<button
					type="button"
					class="nearby"
					aria-haspopup="dialog"
					onmousedown={(event) => event.preventDefault()}
					onkeydown={buttonKeys}
					onclick={openMap}
				>
					<Icon name={map.tiles ? 'map' : 'search'} size={20} />
					{map.tiles ? m.map_open() : m.map_open_list()}
				</button>
			{/if}
			{#if near?.length === 0}<p class="text">{emptyText()}</p>{/if}
			{#if shown}
				<ul
					id="{id}-list"
					role="listbox"
					aria-label={near ? m.station_nearby_stations() : m.station_suggestions()}
				>
					{#each stations as station, index (keyOf(station))}
						<!-- Keys: the field keeps the focus and has them. A tap needs no key. -->
						<!-- svelte-ignore a11y_click_events_have_key_events -->
						<li
							id="{id}-option-{index}"
							role="option"
							aria-selected={selected(station)}
							class={{ active: index === active }}
							onmousedown={(event) => event.preventDefault()}
							onclick={() => choose(pick(station))}
						>
							<span class="name">{station.name}</span>
							<span class="meta">
								{near ? distanceText(near[index].distance) : visitsText(station)}
							</span>
						</li>
					{/each}
				</ul>
			{/if}
			{#if near?.length}<p class="text">{typeText()}</p>{/if}
		</div>
	{/if}
	<p class="visually-hidden" role="status">{announced}</p>
</div>
{#if onMap && map}
	<StationMap {vehicleId} info={map} ontake={closeMap} onclose={() => closeMap(null)} />
{/if}

<style>
	.station {
		width: 100%;
		min-width: 0;
	}
	.remove {
		margin-top: var(--space-2);
	}
	/* Solid and flat: a list that must stay readable over anything, so no glass. */
	.panel {
		margin: var(--space-1) 0 var(--space-2);
		overflow: hidden;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--surface);
		scroll-margin-block: var(--space-3);
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.nearby {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: 100%;
		min-height: var(--tap);
		padding: var(--space-2) var(--space-3);
		border: 0;
		background: none;
		color: var(--accent-text);
		font-weight: 600;
		text-align: start;
		overflow-wrap: anywhere;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.nearby:active {
		background: var(--tint);
	}
	.nearby:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.nearby[aria-disabled='true'] {
		color: var(--text-secondary);
		cursor: default;
	}
	.text {
		margin: 0;
		padding: var(--space-2) var(--space-3);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	/* On the desktop it lies over the fields below instead of pushing them down. */
	@media (min-width: 1100px) {
		.station {
			position: relative;
		}
		.panel {
			position: absolute;
			inset: calc(100% + 0.25rem) 0 auto;
			z-index: 3;
			margin: 0;
			box-shadow: var(--shadow-sheet);
		}
	}
	.panel > * + * {
		border-top: 0.5px solid var(--separator);
	}
	li {
		display: flex;
		flex-direction: column;
		justify-content: center;
		min-height: var(--tap);
		padding: var(--space-2) var(--space-3);
		cursor: pointer;
		overflow-wrap: anywhere;
		-webkit-tap-highlight-color: transparent;
	}
	li + li {
		border-top: 0.5px solid var(--separator);
	}
	li:active,
	li.active {
		background: var(--tint);
	}
	li.active {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	li[aria-selected='true'] .name::after {
		content: ' \2713';
		color: var(--accent-text);
	}
	.name {
		font-weight: 600;
	}
	.meta {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
