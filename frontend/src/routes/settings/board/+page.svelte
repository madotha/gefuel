<script lang="ts">
	import BoardEditor from '#lib/dashboard/BoardEditor.svelte';
	import { hasBoard } from '#lib/dashboard/board.ts';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Notice, TopBar } from '#lib/ui/index.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';

	/** "Adjust the overview": which tiles stand on it, and in which order. */
	let { data } = $props();

	const back = backTo('/settings', { from: 'any', replace: true });
	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
</script>

{#if data.me}
	<main class="page stack">
		<TopBar title={m.board_title()} onback={back} backLabel={m.action_back()} section />
		{#if !hasBoard(data.me)}
			<!-- The app is newer than the server for a while after a way back. -->
			<Notice>{m.board_needs_server()}</Notice>
		{:else}
			{#key vehicle?.id}
				<BoardEditor me={data.me} {vehicle} vehicles={data.vehicles ?? []} />
			{/key}
		{/if}
	</main>
{/if}
