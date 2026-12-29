<script lang="ts" generics="N extends StatName">
	import type { Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Me, PeriodChoice, StatAnswers, StatName, Vehicle } from '#lib/api/client.ts';
	import YearChoice from '#lib/costs/YearChoice.svelte';
	import BoardSwitch from '#lib/dashboard/BoardSwitch.svelte';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import SubPage from '#lib/plans/SubPage.svelte';
	import { desktop, SegmentedControl } from '#lib/ui/index.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import { periodOf, periodQuery } from './period.ts';
	import StatAnswer from './StatAnswer.svelte';
	import type { StatView } from './view.ts';

	/**
	 * The page of a statistic, the same for each: the period in the address, the number with its base and what it is compared with, the
	 * chart, facts, notes and the table. A statistic brings its words (`view`) and its chart.
	 */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		/** The statistic, as in its address. */
		name: N;
		title: string;
		view: (answer: StatAnswers[N]) => StatView;
		/** Only drawn when the answer has a table (both show the same numbers), or for a list that stands in its place. */
		chart: Snippet<[answer: StatAnswers[N]]>;
		/** What the page will show, for a vehicle without a fuel stop. */
		empty: (vehicle: string) => string;
	}

	let { me, vehicles, name, title, view, chart, empty }: Props = $props();

	const period = $derived(periodOf(page.url.searchParams));
	/** The vehicle that SubPage shows. */
	const vehicleId = $derived(activeVehicle(vehicles, me.default_vehicle_id)?.id);
	let told = $state.raw<{ of: string; years: number[]; offered: boolean } | null>(null);
	/** The years with a stop, newest first. Null: not known yet; those of another vehicle say nothing about this one. */
	const known = $derived(told !== null && told.of === vehicleId ? told.years : null);
	/** The statistic has something for this vehicle, or nobody knows yet. */
	const offered = $derived(told === null || told.of !== vehicleId || told.offered);
	/** With the one of the address, whatever it is. */
	const years = $derived.by(() => {
		const all = known ?? [];
		return typeof period !== 'number' || all.includes(period)
			? all
			: [...all, period].sort((a, b) => b - a);
	});

	function choose(next: PeriodChoice) {
		// One step in the browser's history, however many periods are looked at.
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address
		void goto(page.url.pathname + periodQuery(next), { replace: true, reset: false });
	}

	function chooseSegment(segment: string) {
		if (segment === 'year') choose(known?.[0] ?? Number(localDate().slice(0, 4)));
		else choose(segment as PeriodChoice);
	}
</script>

{#snippet periods()}
	<!-- Without a stop there is nothing to choose, nor on a page that is not offered. -->
	{#if offered && known?.length !== 0}
		<SegmentedControl
			label={m.stat_period()}
			quiet
			tight
			options={[
				{ value: '3m', label: m.stat_period_3m() },
				{ value: '12m', label: m.stat_period_12m() },
				{ value: 'year', label: m.stats_year() },
				{ value: 'all', label: m.stat_period_all() }
			]}
			bind:value={() => (typeof period === 'number' ? 'year' : period), chooseSegment}
		/>
	{/if}
{/snippet}
{#snippet year()}
	{#if offered && typeof period === 'number'}
		<YearChoice {years} shown={period} onchoose={choose} />
	{/if}
{/snippet}
{#snippet tools()}
	<div class="tools">
		{@render year()}
		<div class="periods">{@render periods()}</div>
	</div>
{/snippet}

<SubPage {me} {vehicles} {title} parent="/" from={['/stats/all']} wide aside={year} action={tools}>
	{#snippet content(vehicle)}
		{#if !desktop.current}<div class="above">{@render periods()}</div>{/if}
		<StatAnswer
			{vehicle}
			{name}
			{period}
			{view}
			{chart}
			{empty}
			ontold={(answer) => (told = { of: vehicle.id, ...answer })}
		/>
		{#if offered}<div class="board"><BoardSwitch {me} {vehicle} path="/stats/{name}" /></div>{/if}
	{/snippet}
</SubPage>

<style>
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-2) var(--space-3);
	}
	.periods {
		display: flex;
		width: 25rem;
		max-width: 100%;
	}
	.board {
		margin-top: var(--space-4);
	}
	.above {
		display: flex;
		margin-bottom: var(--space-3);
	}
</style>
