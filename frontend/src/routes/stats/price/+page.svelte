<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { priceDrawing, priceNote, priceView } from '#lib/stats/price.ts';
	import StatPage from '#lib/stats/StatPage.svelte';
	import { LineChart } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="price"
		title={m.stat_title_price()}
		view={priceView}
		empty={(vehicle) => m.stat_price_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<LineChart
				label={m.stat_course()}
				note={priceNote(answer)}
				draw={(most) => priceDrawing(answer, most)}
			/>
		{/snippet}
	</StatPage>
{/if}
