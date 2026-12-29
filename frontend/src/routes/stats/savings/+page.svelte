<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { savingsBars, savingsChartLabel, savingsView } from '#lib/stats/savings.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { desktop, MonthBars } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="savings"
		title={m.stat_title_savings()}
		view={savingsView}
		empty={(vehicle) => m.stat_savings_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<MonthBars label={savingsChartLabel(answer)} bars={savingsBars(answer, desktop.current)} />
		{/snippet}
	</StatPage>
{/if}
