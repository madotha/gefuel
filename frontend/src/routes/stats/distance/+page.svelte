<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { distanceBars, distanceChartLabel, distanceView } from '#lib/stats/distance.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { desktop, MonthBars } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="distance"
		title={m.stat_title_distance()}
		view={distanceView}
		empty={(vehicle) => m.stat_distance_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<MonthBars label={distanceChartLabel(answer)} bars={distanceBars(answer, desktop.current)} />
		{/snippet}
	</StatPage>
{/if}
