<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { api, type Station } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { TextField } from '#lib/ui/index.ts';
	import { countText, nameKey, pick, SUGGESTIONS, typeName, visitsText } from './stations.ts';

	/**
	 * The station's name as a combobox: the most visited stations of the vehicle stand below it as soon as it is reached,
	 * typing narrows them down, and one tap takes over the name and its place. Without an answer from the server it is a
	 * plain text field.
	 */
	interface Props {
		vehicleId: string;
		name: string;
		/** The coordinates that belong to the name, as decimal strings; both or neither. */
		lat: string;
		lon: string;
		/**
		 * The coordinates may be the stop's own (a stored one, or the device's location, as when editing), not only a
		 * station's: only a picked station's place goes with its name. Else every place is a station's.
		 */
		own?: boolean;
		error?: string;
	}

	let {
		vehicleId,
		name = $bindable(),
		lat = $bindable(),
		lon = $bindable(),
		own = false,
		error
	}: Props = $props();

	const id = $props.id();
	let found = $state.raw<Station[]>([]);
	let open = $state(false);
	let active = $state(-1);
	let announced = $state('');
	let wrapper: HTMLDivElement;
	let list = $state<HTMLUListElement>();
	let answered = 0;
	/** The height of the footer, so the list scrolls to stand above it. */
	let clearance = $state(0);
	let typing: ReturnType<typeof setTimeout> | undefined;
	let leaving: ReturnType<typeof setTimeout> | undefined;

	const shown = $derived(open && found.length > 0);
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
				pinnedAs = own ? null : nameKey(name);
				pinnedAt = at;
			}
		});
	});

	async function load(query: string) {
		const mine = ++answered;
		try {
			const stations = await api.stations(vehicleId, query, SUGGESTIONS);
			if (mine !== answered) return;
			found = stations;
		} catch {
			if (mine !== answered) return;
			found = [];
		}
		active = -1;
		if (open && found.length > 0) {
			announced = countText(found.length);
			await reveal();
		}
	}

	/** Below the footer's top edge nothing can be read: the list stands above it, and the field stays in view. */
	async function reveal() {
		await tick();
		const footer = document.querySelector<HTMLElement>('.footer');
		clearance = footer ? footer.offsetHeight + 8 : 0;
		await tick();
		list?.scrollIntoView({ block: 'nearest' });
		const top = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) || 0;
		// A list taller than the room: its start with the field counts more than its end, which scrolls into view.
		if (wrapper.getBoundingClientRect().top < top) wrapper.scrollIntoView({ block: 'start' });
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
		if (open) return;
		open = true;
		// The most visited, whatever is in the field: to change a station is to choose another one.
		void load('');
	}

	function left(event: FocusEvent) {
		if (event.relatedTarget instanceof Node && wrapper.contains(event.relatedTarget)) return;
		// A tap on a suggestion may blur the field a moment before it clicks.
		leaving = setTimeout(close, 150);
	}

	function close() {
		clearTimeout(typing);
		open = false;
		active = -1;
		answered += 1;
	}

	function typed(event: Event & { currentTarget: HTMLInputElement }) {
		const next = typeName(
			{ station_name: name, station_lat: lat, station_lon: lon },
			event.currentTarget.value,
			pinnedAs
		);
		name = next.station_name;
		lat = next.station_lat;
		lon = next.station_lon;
		open = true;
		clearTimeout(typing);
		typing = setTimeout(() => void load(name), 150);
	}

	function choose(station: Station) {
		const next = pick(station);
		name = next.station_name;
		lat = next.station_lat;
		lon = next.station_lon;
		pinnedAs = nameKey(name);
		pinnedAt = lat && lon ? `${lat} ${lon}` : '';
		close();
		announced = m.station_picked({ name });
		const field = input();
		field?.focus({ preventScroll: true });
		// The form takes what was typed at a change.
		field?.dispatchEvent(new Event('change', { bubbles: true }));
	}

	function keys(event: KeyboardEvent) {
		if (event.isComposing) return;
		if (event.key === 'Escape' && open) {
			event.preventDefault();
			event.stopPropagation();
			close();
		} else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			if (found.length === 0) return;
			event.preventDefault();
			if (!open) {
				open = true;
				active = event.key === 'ArrowDown' ? 0 : found.length - 1;
				return;
			}
			const last = found.length - 1;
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
			choose(found[active]);
		}
	}

	const selected = (station: Station) =>
		nameKey(name) === nameKey(station.name) &&
		(station.lat ?? '') === lat &&
		(station.lon ?? '') === lon;
</script>

<div class="station" bind:this={wrapper} onfocusin={() => clearTimeout(leaving)} onfocusout={left}>
	<TextField
		label={m.stop_station()}
		value={name}
		maxlength={100}
		autocomplete="off"
		enterkeyhint="done"
		hint={lat && lon && !shown ? m.station_pin() : undefined}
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
	{#if shown}
		<ul
			id="{id}-list"
			class="list"
			style:scroll-margin-bottom="{clearance}px"
			role="listbox"
			aria-label={m.station_suggestions()}
			bind:this={list}
		>
			{#each found as station, index (`${station.name}|${station.lat}|${station.lon}`)}
				<!-- Keys: the field keeps the focus and has them. A tap needs no key. -->
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<li
					id="{id}-option-{index}"
					role="option"
					aria-selected={selected(station)}
					class={{ active: index === active }}
					onmousedown={(event) => event.preventDefault()}
					onclick={() => choose(station)}
				>
					<span class="name">{station.name}</span>
					<span class="meta">{visitsText(station)}</span>
				</li>
			{/each}
		</ul>
	{/if}
	<p class="visually-hidden" role="status">{announced}</p>
</div>

<style>
	.station {
		width: 100%;
		min-width: 0;
	}
	/* Solid and flat: a list that must stay readable over anything, so no glass. */
	.list {
		margin: var(--space-1) 0 var(--space-2);
		padding: 0;
		list-style: none;
		overflow: hidden;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--surface);
		scroll-margin-block: var(--space-3);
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
