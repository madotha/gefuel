<script lang="ts">
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { InfoCard, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/');
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.add_title()} onback={back} backLabel={m.action_cancel()} />
		{#if data.vehicles?.length === 0}
			<NoVehicle />
		{:else}
			<InfoCard icon="fuel" title={m.add_coming_title()} text={m.add_coming()} />
		{/if}
	</main>
{/if}
