<script lang="ts">
	import VehicleOverview from '#lib/vehicles/VehicleOverview.svelte';
	import { backTo } from '#lib/nav.ts';

	let { data } = $props();

	const back = backTo('/more');
</script>

{#if data.me}
	<VehicleOverview me={data.me} vehicles={data.vehicles} defaultId={data.defaultId} onback={back} />
{/if}
