<script lang="ts">
	import CarSwitcher from '#lib/cars/CarSwitcher.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { InfoCard, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.nav_history()}>
			{#snippet leading()}
				<CarSwitcher cars={data.cars} defaultId={data.me?.default_car_id} />
			{/snippet}
		</TopBar>
		<InfoCard icon="list" title={m.add_coming_title()} text={m.history_coming()} />
	</main>
{/if}
