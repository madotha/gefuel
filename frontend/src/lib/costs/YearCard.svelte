<script lang="ts">
	import type { CostYear } from '#lib/api/client.ts';
	import { formatExact } from '#lib/history/stops.ts';
	import { formatFixed } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { partsOf } from './years.ts';

	/** A year: what it cost, of what, and per kilometre. For fuel alone the average of a month and the cost of 100 km instead of the parts. */
	interface Props {
		year: CostYear;
		currency: string;
		running: boolean;
		/** The vehicle has other costs. */
		split: boolean;
		average: string | null;
	}

	let { year, currency, running, split, average }: Props = $props();

	const parts = $derived(partsOf(year));
	const km = $derived(year.fuel?.driven_km);
</script>

<section class="card" aria-labelledby="cost-year">
	<div class="top">
		<h2 id="cost-year">
			{running ? m.costs_year_so_far({ year: String(year.year) }) : String(year.year)}
		</h2>
		{#if !split}
			<p>{m.cost_group_fuel()}</p>
		{:else if year.cost_per_km}
			<p>
				{[
					km && `${formatFixed(km, 0)} km`,
					m.costs_per_km({ amount: `${formatExact(year.cost_per_km)} ${currency}` })
				]
					.filter(Boolean)
					.join(' · ')}
			</p>
		{:else}
			<p>
				<span aria-hidden="true">– {m.costs_per_km_short()}</span>
				<span class="visually-hidden">{m.home_no_value()} {m.costs_per_km_short()}</span>
				({m.costs_from_km()})
			</p>
		{/if}
	</div>
	<p class="total">
		<span class="number">{formatExact(year.total)}</span> <span class="unit">{currency}</span>
	</p>
	{#if split}
		{#if parts.length > 0}
			<div class="bar" aria-hidden="true">
				{#each parts as { key, share } (key)}<i class={key} style:flex-grow={share}></i>{/each}
			</div>
			<ul>
				{#each parts as { key, name, total } (key)}
					<li>
						<i class={key} aria-hidden="true"></i>
						{name} <strong>{formatExact(total)}</strong>
					</li>
				{/each}
			</ul>
		{/if}
	{:else}
		<dl>
			{#if average}
				<div>
					<dt>{m.costs_month_average()}</dt>
					<dd>{formatExact(average)} {currency}</dd>
				</div>
			{/if}
			{#if year.fuel?.cost_per_100km}
				<div>
					<dt>{m.stats_cost_per_100()}</dt>
					<dd>{formatExact(year.fuel.cost_per_100km)} {currency}</dd>
				</div>
			{/if}
		</dl>
	{/if}
</section>

<style>
	section {
		min-width: 0;
		padding: 0.875rem var(--space-4);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	h2 {
		margin: 0;
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.top p {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		font-variant-numeric: tabular-nums;
	}
	.total {
		margin-top: var(--space-1);
		overflow-wrap: anywhere;
	}
	.number {
		font-size: var(--number-total);
		line-height: 1.2;
	}
	.unit {
		color: var(--text-secondary);
		font-weight: 600;
	}
	.bar {
		display: flex;
		gap: 2px;
		height: 0.75rem;
		margin-block: var(--space-2);
		border-radius: 0.375rem;
		overflow: hidden;
	}
	.bar i {
		flex: 0 1 0;
		min-width: 3px;
	}
	i {
		background: var(--bar-rest);
	}
	.fuel {
		background: var(--bar-fuel);
	}
	.upkeep {
		background: var(--bar-other);
	}
	.fixed {
		background: var(--bar-fixed);
	}
	.on_the_road {
		background: var(--bar-road);
	}
	ul {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1) var(--space-4);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li,
	dl div {
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	li i {
		display: inline-block;
		width: 0.625rem;
		height: 0.625rem;
		border-radius: 50%;
	}
	dl {
		margin: var(--space-2) 0 0;
	}
	dl div {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 var(--space-3);
		padding-block: var(--space-1);
	}
	dt {
		color: var(--text-secondary);
	}
	dd {
		margin: 0;
		font-weight: 600;
	}
	@media (forced-colors: active) {
		i {
			border: 1px solid CanvasText;
		}
	}
</style>
