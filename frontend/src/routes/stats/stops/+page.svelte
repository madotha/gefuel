<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { stopsBars, stopsChartLabel, stopsView } from '#lib/stats/stops.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { desktop, MonthBars } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="stops"
		title={m.stats_stops()}
		view={stopsView}
		empty={(vehicle) => m.stat_stops_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<MonthBars label={stopsChartLabel(answer)} bars={stopsBars(answer, desktop.current)} />
		{/snippet}
	</StatPage>
{/if}
