<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type CostYears,
		type Me,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import Years from '#lib/stats/Years.svelte';
	import { Button, desktop, EmptyState, Icon, MonthBars, Notice } from '#lib/ui/index.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { hide, isHidden } from './mention.ts';
	import { costsOffered } from './offered.ts';
	import YearCard from './YearCard.svelte';
	import { hasOther, monthBars, perMonth, yearOf } from './years.ts';

	/** What a vehicle costs: a year with its parts and months, then all years. Without other costs it is about fuel. */
	interface Props {
		me: Me;
		/** Another vehicle needs another instance ({#key}): numbers never stand under the wrong name. */
		vehicle: Vehicle;
		/** The years there are, for the choice beside the title. */
		onyears: (years: number[], shown: number | null) => void;
	}

	let { me, vehicle, onyears }: Props = $props();

	let answer = $state.raw<CostYears | null>(null);
	let problem = $state('');
	let request = 0;
	let lookedAgain = false;

	async function load(id: string) {
		const mine = (request += 1);
		try {
			const found = await api.costYears(id);
			if (mine !== request) return;
			answer = found;
			problem = '';
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			problem = failureMessage(failure);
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

	const today = localDate();
	const split = $derived(answer !== null && hasOther(answer));
	const year = $derived(answer && yearOf(answer, page.url.searchParams.get('year')));
	$effect(() => {
		const [years, shown] = [(answer?.years ?? []).map((each) => each.year), year?.year ?? null];
		untrack(() => onyears(years, shown));
	});

	let hidden = $state(untrack(() => isHidden(me.id)));
	const mention = $derived(!split && !hidden && costsOffered(me) && canLog(vehicle));
	function hideMention() {
		hide(me.id);
		hidden = true;
		// The button is gone: the focus goes to the top of the page, not nowhere.
		const title = document.querySelector<HTMLElement>('main h1');
		title?.setAttribute('tabindex', '-1');
		title?.focus({ preventScroll: true });
	}
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void load(vehicle.id);
	}}
/>

{#if problem}
	<Notice tone={answer ? 'info' : 'error'}>
		{answer ? m.home_summary_stale({ reason: problem }) : problem}
	</Notice>
	<div class="actions">
		<Button variant="tinted" onclick={() => load(vehicle.id)}>{m.action_retry()}</Button>
	</div>
{/if}

{#if answer === null}
	{#if !problem}<p class="quiet" role="status">{m.costs_loading()}</p>{/if}
{:else if year === null}
	<EmptyState
		title={m.home_first_stop_title()}
		text={canLog(vehicle)
			? m.stats_empty_text({ vehicle: vehicle.name })
			: m.home_first_stop_read_only({ vehicle: vehicle.name })}
		action={canLog(vehicle) ? add : undefined}
	/>
{:else}
	<div class="stack">
		<div class="money">
			<YearCard
				{year}
				currency={answer.currency}
				running={String(year.year) === today.slice(0, 4)}
				{split}
				average={perMonth(answer, year, today)}
			/>
			<section class="card months">
				<MonthBars
					label={m.costs_per_month()}
					bars={monthBars(year, answer.currency, today, split, desktop.current)}
				/>
				{#if split}
					<p class="legend" aria-hidden="true">
						<span><i class="fuel"></i>{m.cost_group_fuel()}</span>
						<span><i></i>{m.nav_costs()}</span>
					</p>
				{/if}
			</section>
		</div>
		<Years years={answer.years} currency={answer.currency} {split} />
		{#if mention}
			<div class="card mention">
				<div>
					<p class="question">{m.costs_mention()}</p>
					<p class="how">{m.costs_mention_text()}</p>
				</div>
				<Button variant="tinted" onclick={hideMention}>{m.costs_mention_hide()}</Button>
			</div>
		{/if}
	</div>
{/if}

{#snippet add()}
	<Button variant="light" size="large" href={resolve('/add')}>
		<Icon name="plus" size={20} weight={2.6} />
		{m.nav_add()}
	</Button>
{/snippet}

<style>
	.money {
		display: grid;
		gap: var(--space-3);
	}
	.months {
		min-width: 0;
		padding: 0.875rem var(--space-4);
	}
	.legend {
		display: flex;
		gap: var(--space-4);
		margin-top: var(--space-2);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.legend i {
		display: inline-block;
		width: 0.625rem;
		height: 0.625rem;
		margin-inline-end: 0.375rem;
		border-radius: 50%;
		background: var(--bar-other);
	}
	.legend .fuel {
		background: var(--bar-fuel);
	}
	.mention {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2) var(--space-3);
		padding: var(--space-3) var(--space-4);
	}
	.mention > div {
		flex: 1 1 12rem;
		min-width: 0;
	}
	.question {
		font-weight: 600;
	}
	.how,
	.quiet {
		color: var(--text-secondary);
	}
	.how {
		font-size: var(--text-footnote);
	}
	.quiet {
		padding-inline: var(--space-1);
	}
	.actions {
		margin-bottom: var(--space-4);
	}
	/* Side by side as soon as there is room; a sheet beside the page takes it away again. */
	@media (min-width: 1100px) {
		.money {
			grid-template-columns: repeat(auto-fit, minmax(min(100%, 24rem), 1fr));
		}
	}
</style>
