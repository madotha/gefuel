<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { MapPlace } from '#lib/api/client.ts';
	import { finderEnabled } from '#lib/finder/enabled.ts';
	import Finder from '#lib/finder/Finder.svelte';
	import { Locating } from '#lib/map/locating.svelte.ts';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, EmptyState, Notice, TopBar } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, activeVehicles } from '#lib/vehicles/vehicles.ts';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';

	let { data } = $props();

	const back = backTo('/more');

	// Switched off: nothing to see here, the way back is "More".
	$effect(() => {
		if (data.me && !finderEnabled(data.me)) void goto(resolve('/more'), { replaceState: true });
	});

	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));

	// The point the page is about stays when another vehicle is chosen, and goes with the page.
	const locating = new Locating();
	let place = $state.raw<MapPlace | null>(null);
</script>

{#snippet switcher()}
	<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
{/snippet}

{#if data.me && finderEnabled(data.me)}
	<main class="page wide">
		<TopBar
			title={m.finder_title()}
			onback={back}
			backLabel={m.more_title()}
			trailing={data.vehicles?.length && !desktop.current ? switcher : undefined}
		/>
		<LookingStrip {vehicle} />
		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		{:else if vehicle === null && activeVehicles(data.vehicles).length === 0}
			<NoVehicle vehicles={data.vehicles} />
		{:else if vehicle === null}
			<EmptyState title={m.home_choose_title()} text={m.home_choose_text()}>
				{#snippet action()}
					<Button
						variant="light"
						size="large"
						onclick={(event) => vehicleSheet.show(event.currentTarget)}
					>
						{m.vehicle_choose()}
					</Button>
				{/snippet}
			</EmptyState>
		{:else}
			{#key vehicle.id}
				<Finder me={data.me} {vehicle} offline={data.offline} {locating} bind:place />
			{/key}
		{/if}
	</main>
{/if}
