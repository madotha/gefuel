<script lang="ts">
	import { reloadStops } from '#lib/history/remove.ts';
	import type { FuelStop, Me, Vehicle } from '#lib/api/client.ts';
	import { hold } from '#lib/leave.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { keptText } from '#lib/offline/texts.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Notice, Sheet } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, fuelName } from '#lib/vehicles/vehicles.ts';
	import { addOpener, closeAdd, isAdding } from './adding.svelte.ts';
	import AddStop from './AddStop.svelte';
	import { savedText } from './answers.ts';

	/** The new stop on the desktop: the form of /add in a sheet, and whoever saves stays on the page behind it. */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
	}

	let { me, vehicles }: Props = $props();

	const open = $derived(isAdding());
	const vehicle = $derived(activeVehicle(vehicles, me.default_vehicle_id));

	// The vehicle can disappear while the form is open (deleted, no longer shared): the form stays, with what is typed.
	let last = $state.raw<Vehicle | null>(null);
	$effect(() => {
		if (vehicle || !open) last = vehicle;
	});
	const shown = $derived(vehicle ?? last);

	let form = $state<AddStop>();

	$effect(() => {
		if (!open) return;
		// A link or a row of the page: the form closes, and what is typed stays as a draft, like with "Back".
		return hold((next) => {
			if (form && !form.safe()) form.cancel();
			else void closeAdd().then(next);
		});
	});

	async function saved(stop: FuelStop | null) {
		await closeAdd();
		toast.show({ text: stop ? savedText(stop) : m.sync_done_one() });
		await reloadStops();
	}

	async function kept(entry: OutboxEntry) {
		await closeAdd();
		toast.show({ text: keptText(entry), ms: 10_000 });
		await reloadStops();
	}
</script>

<Sheet
	{open}
	beside
	over
	title={m.add_sheet_title()}
	note={shown ? `${shown.name} · ${fuelName(shown.fuel_type, shown.fuel_type_other)}` : undefined}
	closeLabel={m.action_close()}
	onclose={() => (form ? form.cancel() : void closeAdd())}
	returnFocus={addOpener()}
>
	{#if shown}
		<AddStop
			bind:this={form}
			inSheet
			userId={me.id}
			vehicle={shown}
			gone={vehicle === null}
			onsaved={saved}
			onkept={kept}
			oncancel={() => void closeAdd()}
			onleft={() => toast.show({ text: m.stop_left_draft() })}
		/>
	{:else if vehicles === null}
		<Notice>{m.vehicles_load_failed()}</Notice>
	{:else if vehicles.length === 0}
		<NoVehicle />
	{:else}
		<Notice tone="info">{m.stop_choose_vehicle()}</Notice>
		<Button onclick={(event) => vehicleSheet.show(event.currentTarget)}>
			{m.vehicle_choose()}
		</Button>
	{/if}
</Sheet>
