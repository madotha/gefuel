<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { chooseVehicleHere, unreachable } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { VehicleSheet } from '#lib/ui/index.ts';
	import { activeVehicle, vehicleChoice } from './vehicles.ts';
	import { vehicleSheet } from './sheet.svelte.ts';

	interface Props {
		vehicles: Vehicle[] | null;
		defaultId: string | null | undefined;
	}

	let { vehicles, defaultId }: Props = $props();

	let busy = $state(false);
	let error = $state('');

	async function pick(id: string) {
		error = '';
		if (id === activeVehicle(vehicles, defaultId)?.id) {
			vehicleSheet.close();
			return;
		}
		busy = true;
		try {
			await api.setDefaultVehicle(id).catch((caught) => {
				// Without a connection the choice counts on this device until the server hears of it.
				const offline = page.data.offline === true && unreachable(failureOf(caught));
				if (!offline || !chooseVehicleHere(page.data.me.id, id)) throw caught;
			});
			// Keeps page.state, so closing the sheet also takes its history entry away.
			await refreshAll();
			vehicleSheet.close();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else error = m.vehicle_switch_failed({ reason: failureMessage(failure) });
		} finally {
			busy = false;
		}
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
	{busy}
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
