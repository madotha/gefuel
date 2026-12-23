<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { VehicleSheet } from '#lib/ui/index.ts';
	import { vehiclePick } from './pick.svelte.ts';
	import { activeVehicle, vehicleChoice } from './vehicles.ts';
	import { vehicleSheet } from './sheet.svelte.ts';

	interface Props {
		vehicles: Vehicle[] | null;
		defaultId: string | null | undefined;
	}

	let { vehicles, defaultId }: Props = $props();

	let error = $state('');

	async function pick(id: string) {
		error = '';
		if (id !== activeVehicle(vehicles, defaultId)?.id) {
			error = (await vehiclePick.choose(id)) ?? '';
			if (error !== '') return;
		}
		// Choosing keeps page.state, so closing the sheet also takes its history entry away.
		vehicleSheet.close();
	}

	/** To a vehicle page: "Back" from there leads to the page the sheet was opened on. */
	function follow(event: MouseEvent, href: string) {
		if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		event.preventDefault();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved below
		vehicleSheet.closeThen(() => void goto(href));
	}

	function close() {
		error = '';
		vehicleSheet.close();
	}
</script>

<VehicleSheet
	open={vehicleSheet.open}
	vehicles={(vehicles ?? []).map((vehicle) => vehicleChoice(vehicle, defaultId))}
	activeId={activeVehicle(vehicles, defaultId)?.id ?? null}
	busy={vehiclePick.busy}
	error={error || (vehicles === null ? m.vehicles_load_failed() : '')}
	texts={{
		title: m.vehicle_choose(),
		close: m.action_close(),
		none: m.vehicle_sheet_none(),
		add: m.vehicle_add(),
		manage: m.vehicle_manage()
	}}
	addHref={resolve('/vehicles/new')}
	manageHref={resolve('/vehicles')}
	onpick={pick}
	onlink={follow}
	onclose={close}
	returnFocus={vehicleSheet.opener}
/>
