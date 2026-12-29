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
	import { canLog, noStopText } from '#lib/vehicles/vehicles.ts';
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
	import { dashboardParts, isTile, type TilePart } from './parts.ts';
	import { dashboardView, localDate, placeholderView, type Shown } from './view.ts';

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
			const answer = await api.vehicleSummary(id, localDate());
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

	const tiles: Record<TilePart, Snippet> = {
		consumption,
		fuel_per_100: fuelPer100,
		since_last: sinceLast,
		last_30_days: last30Days
	};

	const view = $derived(summary && dashboardView(summary));
	$effect(() => {
		if (view !== null) onstops?.();
	});
	// While loading, the same cards without visible numbers, so nothing moves when they arrive.
	const shown = $derived(view ?? placeholderView(vehicle.currency));
	const loading = $derived(summary === null);
	/** A tile without a number opens nothing. */
	const itsHistory = $derived(
		summary?.averages.l_per_100km == null ? undefined : resolve('/stats/consumption')
	);
	const itsCosts = $derived(
		summary?.averages.cost_per_100km == null ? undefined : resolve('/stats/fuel-costs')
	);
	/** Every vehicle with a stop has days since it, and a sum. */
	const itsStops = $derived(view === null ? undefined : resolve('/stats/stops'));
	const itsMoney = $derived(view === null ? undefined : resolve('/stats/fuel-costs'));
	/** The line has two prices at least: before that there is no line to open. */
	const itsPrices = $derived(shown.prices ? resolve('/stats/price') : undefined);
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
			beside={desktop.current && shown.prices ? chart : undefined}
		/>
		{#if dates && !loading}<Pressing vehicle={vehicle.id} />{/if}
		<div class="tiles">
			{#each dashboardParts.filter(isTile) as part (part)}{@render tiles[part]()}{/each}
		</div>
		{#if dashboardParts.includes('price') && shown.prices && !desktop.current}
			<SparklineTile
				icon="tag"
				label={m.home_pump_price()}
				note={shown.prices.note}
				values={shown.prices.values}
				readings={shown.prices.readings}
				description={shown.prices.description}
				href={loading ? undefined : itsPrices}
			/>
		{/if}
	</div>
{/if}

{#if desktop.current}
	<Beside {vehicle} empty={view === null} {around} />
{/if}

{#snippet consumption()}
	{@render tile('drop', m.home_average(), shown.consumption, m.home_average_spoken(), itsHistory)}
{/snippet}
{#snippet fuelPer100()}
	{@render tile('route', m.home_fuel_per_100(), shown.cost, m.home_fuel_per_100_spoken(), itsCosts)}
{/snippet}
{#snippet sinceLast()}
	{@render tile(
		'calendar',
		m.home_since_last(),
		{
			note: desktop.current ? shown.wide.since : undefined,
			...shown.since
		},
		undefined,
		itsStops
	)}
{/snippet}
{#snippet last30Days()}
	{@render tile(
		'chart',
		m.home_last_30_days(),
		{
			note: desktop.current ? shown.wide.recent : undefined,
			...shown.recent
		},
		m.home_last_30_days_spoken(),
		itsMoney
	)}
{/snippet}

{#snippet chart()}
	{#if shown.prices}
		<PriceChart
			label={m.home_pump_price()}
			note={shown.prices.note}
			points={shown.prices.points}
			readings={shown.prices.readings}
			latest={shown.prices.latest}
			description={shown.prices.description}
			href={loading ? undefined : itsPrices}
		/>
	{/if}
{/snippet}

{#snippet tile(
	icon: 'drop' | 'route' | 'calendar' | 'chart',
	label: string,
	part: Shown,
	spokenLabel?: string,
	href?: string
)}
	<StatTile
		{icon}
		{label}
		{spokenLabel}
		value={part.value}
		unit={part.unit}
		note={part.note}
		spokenValue={part.spoken}
		{href}
	/>
{/snippet}

<style>
	/* A quick answer shows no intermediate state at all. */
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
