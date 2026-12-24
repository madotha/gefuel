<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { reloadStops } from '#lib/history/remove.ts';
	import type { FuelStop, Me, Vehicle } from '#lib/api/client.ts';
	import { hold } from '#lib/leave.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { keptText } from '#lib/offline/texts.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { toast, type ToastMessage } from '#lib/toast.svelte.ts';
	import { Button, desktop, Notice, Sheet } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, fuelName } from '#lib/vehicles/vehicles.ts';
	import { addOpener, closeAdd, isAdding } from './adding.svelte.ts';
	import AddStop from './AddStop.svelte';
	import { savedText } from './answers.ts';

	/**
	 * The new stop, in a sheet over the page it was opened from: at the right edge on the desktop, from the bottom on the phone,
	 * almost to the top edge.
	 */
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
	let content = $state<HTMLElement>();

	$effect(() => {
		if (!open) return;
		return hold(
			// A link or a row of the page: the form closes, and what is typed stays as a draft, like with "Back".
			(next) => {
				if (form && !form.safe()) form.cancel();
				else void closeAdd().then(next);
			},
			// "Adjust fields": "Back" from there opens the form again, with its draft.
			(link) => content?.contains(link) === true && (form?.safe() ?? true)
		);
	});

	/** On the desktop whoever saves stays on the page behind; on the phone the dashboard shows the new stop, at its top. */
	async function done(message: ToastMessage) {
		await closeAdd();
		toast.show(message);
		if (desktop.current) await reloadStops();
		else {
			const there = location.pathname === resolve('/');
			await goto(resolve('/'), { replaceState: there, invalidateAll: true });
		}
	}

	const saved = (stop: FuelStop | null) =>
		done({ text: stop ? savedText(stop) : m.sync_done_one() });
	const kept = (entry: OutboxEntry) => done({ text: keptText(entry), ms: 10_000 });
</script>

{#snippet switcher()}
	<VehicleSwitcher {vehicles} defaultId={me.default_vehicle_id} />
{/snippet}

<!-- On the phone the vehicle stays in view and can be changed: a stop must not end up on the wrong one. -->
<Sheet
	{open}
	beside
	over
	tall
	title={m.add_sheet_title()}
	note={shown && desktop.current
		? `${shown.name} · ${fuelName(shown.fuel_type, shown.fuel_type_other)}`
		: undefined}
	tools={vehicles?.length && !desktop.current ? switcher : undefined}
	closeLabel={desktop.current ? m.action_close() : m.action_cancel()}
	onclose={() => (form ? form.cancel() : void closeAdd())}
	start={() => form?.firstField()}
	returnFocus={addOpener()}
>
	<div class="content" bind:this={content}>
		{#if shown}
			<AddStop
				bind:this={form}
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
	</div>
</Sheet>

<style>
	/* No box of its own: the form fills the sheet. */
	.content {
		display: contents;
	}
</style>
