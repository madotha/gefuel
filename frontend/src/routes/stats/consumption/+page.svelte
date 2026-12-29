<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { chartNote, consumptionDrawing, consumptionView } from '#lib/stats/consumption.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { LineChart } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="consumption"
		title={m.home_consumption()}
		view={consumptionView}
		empty={(vehicle) => m.stat_consumption_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<LineChart
				label={m.stat_course()}
				note={chartNote(answer)}
				draw={(most) => consumptionDrawing(answer, most)}
			/>
		{/snippet}
	</StatPage>
{/if}
