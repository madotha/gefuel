<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Me, Vehicle } from '#lib/api/client.ts';
	import { stationQuery } from '#lib/history/filter.ts';
	import { addressOf, otherMapName, valuesOfSpot, type Spot } from '#lib/map/spots.ts';
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { priceCountry } from '#lib/prices/choice.svelte.ts';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import { isCountry } from '#lib/prices/services.ts';
	import { openAdd } from '#lib/stops/adding.svelte.ts';
	import { pick } from '#lib/stops/stations.ts';
	import { Button, Cell, Icon, ListGroup } from '#lib/ui/index.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { motorwayOf } from './motorway.ts';
	import { remembered } from './remembered.svelte.ts';
	import { osmNote, osmPage, routeTo } from './routes.ts';
	import { appName, priceText } from './texts.ts';

	/** What is known of one station, and what one can do with it. The same in the sheet and in the panel on the map. */
	interface Props {
		me: Me;
		vehicle: Vehicle;
		spot: Spot;
		/** The distance in words; empty when it is not known. */
		away: string;
		/** The user stands there: logging the stop comes first. */
		there: boolean;
		/** Asks which map app. */
		onapps: () => void;
	}

	let { me, vehicle, spot, away, there, onapps }: Props = $props();

	const station = $derived(spot.station);
	const osmId = $derived(spot.map?.osm_id ?? station?.osm_id ?? null);
	const country = $derived(spot.map?.country);
	const price = $derived(station && priceText(station));
	/** The history with its stops. A copy an older version left on the device names no stop. */
	const stops = $derived(
		station?.last_stop_id ? resolve('/history') + stationQuery(station.last_stop_id) : undefined
	);

	/** Whether an old station of the vehicle is the one of the map is asked in the form, not decided here. */
	const values = $derived(spot.close && station ? pick(station) : valuesOfSpot(spot));

	function prices() {
		if (!isCountry(country)) return;
		priceCountry.choose(country);
		void goto(resolve('/prices'));
	}
</script>

{#snippet route(main: boolean)}
	{const variant = $derived(main ? 'filled' : 'tinted')}
	{#if remembered.app}
		<Button {variant} href={routeTo(remembered.app, spot.at)} external={m.finder_opens_app()}>
			<Icon name="route" size={20} />
			{m.finder_route()}
		</Button>
	{:else}
		<Button {variant} aria-haspopup="dialog" onclick={onapps}>
			<Icon name="route" size={20} />
			{m.finder_route()}
		</Button>
	{/if}
{/snippet}

{#snippet log(main: boolean)}
	{#if canLog(vehicle)}
		<Button
			variant={main ? 'filled' : 'tinted'}
			onclick={(event) => void openAdd(event.currentTarget, 'fuel', values)}
		>
			<Icon name="fuel" size={20} />
			{m.finder_log()}
		</Button>
	{/if}
{/snippet}

<div class="where">
	{#if away}<p class="away">{away}</p>{/if}
	{#if otherMapName(spot)}<p>{m.map_other_name({ name: otherMapName(spot) ?? '' })}</p>{/if}
	{#if addressOf(spot.map)}<p>{addressOf(spot.map)}</p>{/if}
	{#if motorwayOf(spot) === 'on'}
		<p class="motorway"><Icon name="route" size={16} />{m.finder_motorway_on()}</p>
	{/if}
	{#if there}<p class="there"><Icon name="target" size={16} />{m.finder_there()}</p>{/if}
</div>

{#if station}
	<div class="visits">
		<ListGroup header={m.finder_visits({ vehicle: vehicle.name })}>
			<Cell
				label={m.finder_visited()}
				value={station.visits === 1
					? m.finder_once()
					: m.finder_times({ count: String(station.visits) })}
				hint={stops && m.station_stops_here()}
				href={stops}
			/>
			<Cell label={m.finder_last()} value={formatDate(station.last_visit)} />
			{#if price}<Cell label={m.finder_price_then()} value={price} />{/if}
		</ListGroup>
	</div>
{:else}
	<p class="none">{m.finder_never({ vehicle: vehicle.name })}</p>
{/if}

<div class="buttons">
	{#if there}
		{@render log(true)}
		{@render route(!canLog(vehicle))}
	{:else}
		{@render route(true)}
		{@render log(false)}
	{/if}
</div>

{#if osmId || remembered.app || (pricesEnabled(me) && isCountry(country))}
	<ListGroup footer={osmId ? m.finder_report_text() : undefined}>
		{#if remembered.app}
			<Cell
				icon="route"
				label={m.finder_other_app()}
				hint={m.finder_app_now({ app: appName(remembered.app) })}
				popup
				onclick={onapps}
			/>
		{/if}
		{#if pricesEnabled(me) && isCountry(country)}
			<Cell icon="tag" label={m.finder_prices()} onclick={prices} />
		{/if}
		{#if osmId}
			<Cell icon="map" label={m.finder_osm()} href={osmPage(osmId)} external={m.about_opens()} />
			<Cell
				icon="alert"
				label={m.finder_report()}
				href={osmNote(spot.at)}
				external={m.about_opens()}
			/>
		{/if}
	</ListGroup>
{/if}

<style>
	.where {
		color: var(--text-secondary);
		font-size: var(--text-callout);
		overflow-wrap: anywhere;
	}
	.away {
		color: var(--text);
		font-weight: 600;
	}
	.motorway,
	.there {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		margin-top: var(--space-1);
	}
	.motorway {
		color: var(--text);
		font-weight: 600;
	}
	.there {
		color: var(--accent-text);
		font-weight: 700;
	}
	.none {
		color: var(--text-secondary);
	}
	.visits > :global(section) {
		margin-block: var(--space-2) 0;
	}
	.buttons {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.buttons > :global(*) {
		width: 100%;
	}
	.buttons + :global(section) {
		margin-block: var(--space-2) 0;
	}
</style>
