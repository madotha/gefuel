<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { costsBars, costsChartLabel, fuelCostsView } from '#lib/stats/fuelCosts.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { desktop, MonthBars } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="fuel-costs"
		title={m.stat_title_fuel_costs()}
		view={fuelCostsView}
		empty={(vehicle) => m.stat_fuel_costs_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<MonthBars label={costsChartLabel(answer)} bars={costsBars(answer, desktop.current)} />
		{/snippet}
	</StatPage>
{/if}
