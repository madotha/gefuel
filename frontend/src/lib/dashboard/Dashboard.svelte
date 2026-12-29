<script lang="ts">
	import type { Snippet } from 'svelte';
	import { goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type Vehicle,
		type VehicleSummary
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { savedSummary, saveSummary, unreachable } from '#lib/offline/cache.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import Pressing from '#lib/plans/Pressing.svelte';
	import { planList } from '#lib/plans/plans.svelte.ts';
	import Beside from './Beside.svelte';
	import { canLog, isArchived, noStopText } from '#lib/vehicles/vehicles.ts';
	import {
		Button,
		desktop,
		EmptyState,
		HeroCard,
		Icon,
		Notice,
		PriceChart,
		SparklineTile,
		StatTile
	} from '#lib/ui/index.ts';
	import { askSummary } from './ask.ts';
	import BarsTile from './BarsTile.svelte';
	import { boardFor, boardOf, isClassic, tilesAhead, tilesToAsk } from './board.ts';
	import { classicTiles, placeholderTile, tilesShown, type Link, type TileShown } from './tiles.ts';
	import { dashboardView, localDate, placeholderView } from './view.ts';

	interface Props {
		/** Another vehicle needs another instance ({#key}): numbers never stand under the wrong name. */
		vehicle: Vehicle;
		/** What comes due is shown: costs are not switched off. */
		dates?: boolean;
		/** On the desktop: the rows that lead to stations and prices, which stand with what belongs to the vehicle. */
		around?: Snippet;
		/** The vehicle has a stop. */
		onstops?: () => void;
	}

	let { vehicle, dates = false, around, onstops }: Props = $props();

	let summary = $state.raw<VehicleSummary | null>(null);
	let problem = $state('');
	let request = 0;
	let lookedAgain = false;

	const pause = () => new Promise<void>((done) => setTimeout(done, 400));
	const user = () => page.data.me?.id as string | undefined;

	async function load(id: string) {
		request += 1;
		const mine = request;
		const plans = dates ? planList.load(id) : Promise.resolve();
		try {
			const today = localDate();
			const answer = await askSummary(
				(tiles) => api.vehicleSummary(id, today, tiles),
				tilesToAsk(boardOf(page.data.me, vehicle))
			);
			// They stand above the tiles: both come at once, so nothing moves. The numbers do not wait for long.
			if (summary === null && planList.of(id) === null) await Promise.race([plans, pause()]);
			if (mine !== request) return;
			summary = answer;
			problem = '';
			const account = user();
			if (account !== undefined) void saveSummary(account, id, answer);
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const account = user();
			if (summary === null && account !== undefined && unreachable(failure)) {
				const saved = await savedSummary(account, id);
				if (mine !== request) return;
				summary = saved;
			}
			problem = failure.kind === 'validation' ? m.home_clock_wrong() : failureMessage(failure);
			// Deleted, or no longer shared: ask once which vehicles there are now.
			if (failure.kind === 'problem' && failure.status === 404 && !lookedAgain) {
				lookedAgain = true;
				await invalidateAll();
			}
		}
	}

	// `vehicle` is a new object after every refresh of the page's data, so this also runs then.
	$effect(() => {
		void load(vehicle.id);
		return () => {
			// A late answer of the previous request is ignored.
			request += 1;
		};
	});

	function refresh() {
		if (document.visibilityState === 'visible') void load(vehicle.id);
	}

	function retry() {
		problem = '';
		// Everything runs on what is stored: the account first, then this loads by itself.
		if (page.data.offline === true) void refreshAll();
		else void load(vehicle.id);
	}

	const view = $derived(summary && dashboardView(summary));
	$effect(() => {
		if (view !== null) onstops?.();
	});
	// While loading, the same cards without visible numbers, so nothing moves when they arrive.
	const shown = $derived(view ?? placeholderView(vehicle.currency));
	const loading = $derived(summary === null);
	/** Whose choice counts here: that for this vehicle only, or the one for all. */
	const board = $derived(boardOf(page.data.me, vehicle));
	/** The tiles of the board, made from the entries of the answer; before it, the ones that will be there. */
	const classic = $derived(summary !== null && isClassic(board, summary.tiles));
	const entries = $derived(summary === null ? {} : (summary.tiles ?? classicTiles(summary)));
	const shownTiles = $derived<TileShown[]>(
		summary === null
			? tilesAhead(board).map((id) => placeholderTile(id, vehicle.currency))
			: tilesShown(boardFor(board, entries, classic), entries, {
					today: summary.averages.to,
					currency: summary.currency,
					archived: isArchived(vehicle)
				})
	);
	/** On the desktop the line of the price stands in the green card, beside the last stop. */
	const inCard = $derived(desktop.current ? shownTiles.find(({ prices }) => prices) : undefined);
	const inGrid = $derived(shownTiles.filter((tile) => tile !== inCard));
	const hrefOf = ({ path, query }: Link) => `${resolve(path)}${query ?? ''}`;
	/** Without a number a tile opens nothing, and while loading none. */
	const linkOf = (tile: TileShown) => (loading || !tile.link ? undefined : hrefOf(tile.link));
	/** Without a connection the numbers are those of the last time: no news worth an alarm. */
	const old = $derived(summary !== null && page.data.offline === true);
	/** The card of the waiting stops says it too, and its button tries again: one notice is enough. */
	const saidAbove = $derived(old && outbox.entries.some(({ state }) => state === 'waiting'));
</script>

<svelte:document onvisibilitychange={refresh} />

{#if problem && !saidAbove}
	<div>
		<Notice tone={old ? 'info' : 'error'}>
			{summary === null
				? m.home_summary_failed({ reason: problem })
				: m.home_summary_stale({ reason: problem })}
		</Notice>
		<Button variant={old ? 'tinted' : undefined} onclick={retry}>{m.action_retry()}</Button>
	</div>
{/if}

{#if summary !== null && view === null}
	<!-- Something can come due before the first fuel stop. -->
	{#if dates}<Pressing vehicle={vehicle.id} />{/if}
	<!-- The labelled button only while there is no stop: afterwards the add button is enough. -->
	{#if canLog(vehicle)}
		<EmptyState
			title={m.home_first_stop_title()}
			text={m.home_first_stop_text({ vehicle: vehicle.name })}
		>
			{#snippet action()}
				<Button variant="light" size="large" href={resolve('/add')}>
					<Icon name="plus" size={20} weight={2.6} />
					{m.nav_add()}
				</Button>
			{/snippet}
		</EmptyState>
	{:else}
		<EmptyState title={m.home_first_stop_title()} text={noStopText(vehicle)} />
	{/if}
{:else if view !== null || !problem}
	{#if loading}<p class="visually-hidden" role="status">{m.home_loading()}</p>{/if}
	<div class={['stack', { loading }]} aria-hidden={loading}>
		<HeroCard
			icon="fuel"
			title={m.home_last_stop()}
			meta={shown.last.date}
			value={shown.last.amount}
			unit={shown.last.currency}
			stats={shown.last.stats}
			href={loading ? undefined : `${resolve('/history')}/${shown.last.id}`}
			beside={inCard ? chart : undefined}
		/>
		{#if dates && !loading}<Pressing vehicle={vehicle.id} />{/if}
		{#if inGrid.length > 0}
			<div class={['tiles', 'dense', { four: desktop.current }]}>
				{#each inGrid as tile (tile.id)}
					{#if tile.wide}
						<div class="wide">{@render cell(tile)}</div>
					{:else}
						{@render cell(tile)}
					{/if}
				{/each}
			</div>
		{/if}
	</div>
{/if}

{#if desktop.current}
	<Beside {vehicle} empty={view === null} {around} />
{/if}

{#snippet chart()}
	{#if inCard?.prices}
		<PriceChart
			label={m.home_pump_price()}
			note={inCard.prices.note}
			points={inCard.prices.points}
			readings={inCard.prices.readings}
			latest={inCard.prices.latest}
			description={inCard.prices.description}
			href={linkOf(inCard)}
		/>
	{/if}
{/snippet}

{#snippet cell(tile: TileShown)}
	{#if tile.prices}
		<SparklineTile
			icon={tile.icon}
			label={tile.label}
			note={tile.prices.note}
			values={tile.prices.values}
			readings={tile.prices.readings}
			description={tile.prices.description}
			href={linkOf(tile)}
		/>
	{:else if tile.bars}
		<BarsTile
			icon={tile.icon}
			label={tile.label}
			value={tile.value}
			unit={tile.unit}
			note={tile.note}
			spoken={tile.spoken}
			months={tile.bars.months}
			description={tile.bars.description}
			href={linkOf(tile)}
		/>
	{:else}
		<StatTile
			icon={tile.icon}
			label={tile.label}
			spokenLabel={tile.spokenLabel}
			value={tile.value}
			unit={tile.unit}
			note={desktop.current && tile.more ? tile.more : tile.note}
			spokenValue={tile.spoken}
			href={linkOf(tile)}
		/>
	{/if}
{/snippet}

<style>
	/* A quick answer shows no intermediate state at all. */
	.dense {
		grid-auto-flow: row dense;
	}
	/* On the desktop four columns, as the first four tiles of the standard have always had. */
	.four {
		grid-template-columns: repeat(4, minmax(0, 1fr));
	}
	/* A wide tile takes the width of two small ones. */
	.wide {
		grid-column: span 2;
		min-width: 0;
	}
	/* On a phone, also with large text, one tile in a row. */
	@media (max-width: 40em) {
		.wide {
			grid-column: 1 / -1;
		}
	}
	.loading {
		animation: appear 0.2s 0.15s both;
	}
	.loading :global(:is(.number, .unit, .stat-unit, .meta, .note)) {
		visibility: hidden;
	}
	@keyframes appear {
		from {
			opacity: 0;
		}
	}
</style>
