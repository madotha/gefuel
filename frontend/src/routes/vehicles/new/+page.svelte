<script lang="ts">
	import { refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Vehicle } from '#lib/api/client.ts';
	import AddVehicle from '#lib/vehicles/AddVehicle.svelte';
	import { activeVehicles } from '#lib/vehicles/vehicles.ts';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { Cell, ListGroup, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	// Back to where "add a vehicle" was tapped: the dashboard, with the form for a stop over it, the list of vehicles.
	const back = backTo('/vehicles', { from: ['/vehicles'], replace: true });

	async function added(vehicle: Vehicle) {
		// The page it goes back to opens with what the app knows: the new vehicle has to be part of that.
		await refreshAll();
		vehicleNotice.leave(m.vehicle_added({ name: vehicle.name }));
		back();
	}
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.vehicle_new_title()} onback={back} backLabel={m.action_cancel()} />
		<AddVehicle
			currency={data.me.default_currency ?? data.me.instance_currency}
			askDefault={(activeVehicles(data.vehicles)?.length ?? 0) > 0}
			onadded={added}
		/>
		<ListGroup>
			<Cell
				icon="upload"
				label={m.import_from_table()}
				hint={m.import_new_vehicle_hint()}
				href={resolve('/settings/import')}
			/>
		</ListGroup>
	</main>
{/if}
