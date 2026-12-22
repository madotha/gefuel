<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		redirectFor,
		type Vehicle,
		type VehicleSummary
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import {
		Button,
		EmptyState,
		HeroCard,
		Icon,
		Notice,
		SparklineTile,
		StatTile
	} from '#lib/ui/index.ts';
	import { dashboardView, localDate, placeholderView, type Shown } from './view.ts';

	interface Props {
		/** Another vehicle needs another instance ({#key}): numbers never stand under the wrong name. */
		vehicle: Vehicle;
	}

	let { vehicle }: Props = $props();

	let summary = $state.raw<VehicleSummary | null>(null);
	let problem = $state('');
	let request = 0;
	let lookedAgain = false;

	async function load(id: string) {
		request += 1;
		const mine = request;
		try {
			const answer = await api.vehicleSummary(id, localDate());
			if (mine !== request) return;
			summary = answer;
			problem = '';
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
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
		void load(vehicle.id);
	}

	const view = $derived(summary && dashboardView(summary));
	// While loading, the same cards without visible numbers, so nothing moves when they arrive.
	const shown = $derived(view ?? placeholderView(vehicle.currency));
	const loading = $derived(summary === null);
</script>

<svelte:document onvisibilitychange={refresh} />

{#if problem}
	<div>
		<Notice>
			{summary === null
				? m.home_summary_failed({ reason: problem })
				: m.home_summary_stale({ reason: problem })}
		</Notice>
		<Button onclick={retry}>{m.action_retry()}</Button>
	</div>
{/if}

{#if summary !== null && view === null}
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
		<EmptyState
			title={m.home_first_stop_title()}
			text={m.home_first_stop_read_only({ vehicle: vehicle.name })}
		/>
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
		/>
		<div class="tiles">
			{@render tile('drop', m.home_average(), shown.consumption, m.home_average_spoken())}
			{@render tile('route', m.home_cost_per_100(), shown.cost, m.home_cost_per_100_spoken())}
			{@render tile('calendar', m.home_since_last(), shown.since)}
			{@render tile('chart', m.home_last_30_days(), shown.recent, m.home_last_30_days_spoken())}
		</div>
		{#if shown.prices}
			<SparklineTile
				icon="tag"
				label={m.home_price_per_l()}
				note={shown.prices.note}
				values={shown.prices.values}
				description={shown.prices.description}
			/>
		{/if}
	</div>
{/if}

{#snippet tile(
	icon: 'drop' | 'route' | 'calendar' | 'chart',
	label: string,
	part: Shown,
	spokenLabel?: string
)}
	<StatTile
		{icon}
		{label}
		{spokenLabel}
		value={part.value}
		unit={part.unit}
		note={part.note}
		spokenValue={part.spoken}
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
