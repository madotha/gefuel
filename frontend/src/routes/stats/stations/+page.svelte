<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import StationList from '#lib/stats/StationList.svelte';
	import { stationRows, stationsView } from '#lib/stats/stations.ts';
	import StatPage from '#lib/stats/StatPage.svelte';

	let { data } = $props();
</script>

{#if data.me}
	<StatPage
		me={data.me}
		vehicles={data.vehicles}
		name="stations"
		title={m.stat_title_stations()}
		view={stationsView}
		empty={(vehicle) => m.stat_stations_empty({ vehicle })}
	>
		{#snippet chart(answer)}
			<StationList rows={stationRows(answer)} />
		{/snippet}
	</StatPage>
{/if}
