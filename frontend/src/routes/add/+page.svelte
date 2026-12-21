<script lang="ts">
	import NoCar from '#lib/cars/NoCar.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { InfoCard, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/');
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.add_title()} onback={back} backLabel={m.action_cancel()} />
		{#if data.cars?.length === 0}
			<NoCar />
		{:else}
			<InfoCard icon="fuel" title={m.add_coming_title()} text={m.add_coming()} />
		{/if}
	</main>
{/if}
