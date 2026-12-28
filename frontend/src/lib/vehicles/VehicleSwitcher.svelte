<script lang="ts">
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { VehiclePill } from '#lib/ui/index.ts';
	import { activeVehicle, activeVehicles, vehicleIcon } from './vehicles.ts';
	import { vehicleSheet } from './sheet.svelte.ts';

	interface Props {
		vehicles: Vehicle[] | null;
		defaultId: string | null | undefined;
	}

	let { vehicles, defaultId }: Props = $props();

	const active = $derived(activeVehicle(vehicles, defaultId));
	const name = $derived(
		active?.name ?? (activeVehicles(vehicles)?.length === 0 ? m.vehicle_none() : m.vehicle_choose())
	);
</script>

<VehiclePill
	{name}
	icon={vehicleIcon(active?.vehicle_kind)}
	label={m.vehicle_switcher_label()}
	onclick={(event) => vehicleSheet.show(event.currentTarget)}
/>
