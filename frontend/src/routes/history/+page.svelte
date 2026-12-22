<script lang="ts">
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { InfoCard, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.nav_history()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>
		<InfoCard icon="list" title={m.add_coming_title()} text={m.history_coming()} />
	</main>
{/if}
