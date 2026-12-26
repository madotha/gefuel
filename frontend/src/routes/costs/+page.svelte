<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { m } from '#lib/paraglide/messages.js';
	import Costs from '#lib/costs/Costs.svelte';
	import YearChoice from '#lib/costs/YearChoice.svelte';
	import { Button, EmptyState, Notice, TopBar } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';

	let { data } = $props();

	let years = $state.raw<number[]>([]);
	let shown = $state<number | null>(null);

	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
</script>

{#snippet choice()}{#if vehicle}<YearChoice {years} {shown} />{/if}{/snippet}

{#if data.me}
	<main class="page wide">
		<TopBar title={m.nav_costs()} aside={choice} action={choice}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>
		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		{:else if data.vehicles.length === 0}
			<NoVehicle />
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
				<Costs
					me={data.me}
					{vehicle}
					onyears={(all, year) => {
						years = all;
						shown = year;
					}}
				/>
			{/key}
		{/if}
	</main>
{/if}
