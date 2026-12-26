<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Cost, Me, Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, desktop, Icon, ListGroup, Notice } from '#lib/ui/index.ts';
	import { mayAdd } from './offered.ts';
	import { newPlan } from './open.svelte.ts';
	import PartRow from './PartRow.svelte';
	import PlanList from './PlanList.svelte';
	import { planList } from './plans.svelte.ts';
	import { contractsOf, datesOf, isEnded } from './plans.ts';

	/**
	 * On the page "Costs": the next dates, then contracts and parts, on the desktop in cards of their own. Whatever has nothing in it is left out;
	 * without any plan the first card says what it is for.
	 */
	interface Props {
		me: Me;
		vehicle: Vehicle;
		/** The newest parts and how many there are. */
		parts: { newest: Cost[]; count: number } | null;
	}

	let { me, vehicle, parts }: Props = $props();

	const NEXT = 3;
	const ROWS = 2;
	const plans = $derived(planList.of(vehicle.id));
	const odometer = $derived(planList.odometer(vehicle.id));
	const failure = $derived(planList.failure(vehicle.id));
	const dates = $derived(datesOf(plans ?? []));
	const contracts = $derived(contractsOf(plans ?? []));
	const running = $derived(contracts.filter((plan) => !isEnded(plan)));
	const add = $derived(mayAdd(me, vehicle));
	/** Done ones are only in the full list. */
	const some = $derived((plans?.length ?? 0) > 0);
</script>

{#snippet head(id: string, title: string, href: ReturnType<typeof resolve>, count: number)}
	<div class="head">
		<h2 {id}>{title}</h2>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the caller -->
		<a {href}>
			{count > 0 ? m.plans_all({ count: String(count) }) : m.plans_show()}
			<span class="visually-hidden">: {title}</span>
			<Icon name="right" size={16} weight={2.4} />
		</a>
	</div>
{/snippet}

{#snippet buttons()}
	<div class="buttons">
		<Button
			variant="tinted"
			aria-haspopup="dialog"
			onclick={(event) => newPlan(vehicle.id, 'task', event.currentTarget)}
		>
			<Icon name="plus" size={18} weight={2.6} />
			{m.plan_word()}
		</Button>
		<Button
			variant="tinted"
			aria-haspopup="dialog"
			onclick={(event) => newPlan(vehicle.id, 'contract', event.currentTarget)}
		>
			<Icon name="plus" size={18} weight={2.6} />
			{m.contract_word()}
		</Button>
	</div>
{/snippet}

{#if failure && plans === null}
	<Notice>{m.plans_failed({ reason: failureMessage(failure) })}</Notice>
	<div>
		<Button variant="tinted" onclick={() => planList.load(vehicle.id)}>{m.action_retry()}</Button>
	</div>
{:else if plans !== null}
	{#if some || add}
		<section class="card" aria-labelledby="dates">
			{#if some}
				{@render head('dates', m.plans_title(), resolve('/costs/plans'), dates.length)}
			{:else}
				<div class="head"><h2 id="dates">{m.plans_title()}</h2></div>
			{/if}
			{#if dates.length > 0}
				<PlanList vehicle={vehicle.id} plans={dates.slice(0, NEXT)} {odometer} labelledby="dates" />
			{:else}
				<p class="none">{some ? m.plans_none_open() : m.plans_first()}</p>
			{/if}
			<!-- The desktop has them in the line of the page's title. -->
			{#if add && !(desktop.current && some)}{@render buttons()}{/if}
		</section>
	{/if}
	{#if desktop.current}
		{#if contracts.length > 0}
			<section class="card" aria-labelledby="contracts">
				{@render head(
					'contracts',
					m.contracts_title(),
					resolve('/costs/contracts'),
					contracts.length
				)}
				<PlanList
					vehicle={vehicle.id}
					plans={(running.length > 0 ? running : contracts).slice(0, ROWS)}
					{odometer}
					labelledby="contracts"
				/>
			</section>
		{/if}
		{#if parts && parts.count > 0}
			<section class="card" aria-labelledby="parts">
				{@render head('parts', m.parts_title(), resolve('/costs/parts'), parts.count)}
				<ul aria-labelledby="parts">
					{#each parts.newest.slice(0, ROWS) as part (part.id)}<PartRow {part} short />{/each}
				</ul>
			</section>
		{/if}
	{:else if contracts.length > 0 || (parts && parts.count > 0)}
		<ListGroup>
			{#if contracts.length > 0}
				<Cell
					icon="document"
					label={m.contracts_title()}
					value={String(contracts.length)}
					href={resolve('/costs/contracts')}
				/>
			{/if}
			{#if parts && parts.count > 0}
				<Cell
					icon="box"
					label={m.parts_title()}
					value={String(parts.count)}
					href={resolve('/costs/parts')}
				/>
			{/if}
		</ListGroup>
	{/if}
{/if}

<style>
	section {
		min-width: 0;
		overflow: hidden;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
		min-height: var(--tap);
		padding-inline: var(--space-4);
	}
	h2 {
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.head a {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		min-height: var(--tap);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 600;
		text-decoration: none;
	}
	.none {
		padding: 0 var(--space-4) var(--space-3);
		color: var(--text-secondary);
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
		padding: var(--space-2) var(--space-4) var(--space-4);
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
</style>
