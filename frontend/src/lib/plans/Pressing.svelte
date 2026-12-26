<script lang="ts">
	import { resolve } from '$app/paths';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import PlanList from './PlanList.svelte';
	import { planList } from './plans.svelte.ts';
	import { pressingOf } from './plans.ts';

	/**
	 * On the overview: at most two plans, only while something is overdue or before long. The overview loads them. What the person has put
	 * off is not here until that day.
	 */
	let { vehicle }: { vehicle: string } = $props();

	const SHOWN = 2;
	const plans = $derived(pressingOf(planList.of(vehicle) ?? [], localDate()));
	const more = $derived(plans.length - SHOWN);
</script>

{#if plans.length > 0}
	<section class="card" aria-labelledby="pressing">
		<h2 id="pressing" class="visually-hidden">{m.plans_title()}</h2>
		<PlanList
			{vehicle}
			plans={plans.slice(0, SHOWN)}
			odometer={planList.odometer(vehicle)}
			labelledby="pressing"
		/>
		{#if more > 0}
			<a href={resolve('/costs/plans')}>
				{more === 1 ? m.plans_one_more() : m.plans_more({ count: String(more) })}
				<Icon name="right" size={16} weight={2.4} />
			</a>
		{/if}
	</section>
{/if}

<style>
	section {
		overflow: hidden;
	}
	a {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		min-height: var(--tap);
		padding: 0 var(--space-4);
		border-top: 0.5px solid var(--separator);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 600;
		text-decoration: none;
	}
	a:active {
		background: var(--tint);
	}
	a:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
</style>
