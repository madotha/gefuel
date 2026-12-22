<script lang="ts">
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { InfoCard, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.nav_stats()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>
		<InfoCard icon="chart" title={m.add_coming_title()} text={m.stats_coming()} />
	</main>
{/if}
