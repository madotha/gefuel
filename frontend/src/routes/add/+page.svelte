<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { FuelStop, Vehicle } from '#lib/api/client.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { keptText } from '#lib/offline/texts.ts';
	import AddStop from '#lib/stops/AddStop.svelte';
	import { savedText } from '#lib/stops/answers.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Notice, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/');
	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));

	// The vehicle can disappear while the form is open (deleted, no longer shared): the form stays, with what is typed.
	let last = $state.raw<Vehicle | null>(null);
	$effect(() => {
		if (vehicle) last = vehicle;
	});
	const shown = $derived(vehicle ?? last);

	let form = $state<AddStop>();

	/** Always to the dashboard, wherever the form was opened, and to its top: the new stop is there. */
	async function saved(stop: FuelStop | null) {
		toast.show({ text: stop ? savedText(stop) : m.sync_done_one() });
		await goto(resolve('/'), { replaceState: true, invalidateAll: true });
	}

	/** Also there: the dashboard shows how many stops wait. */
	async function kept(entry: OutboxEntry) {
		toast.show({ text: keptText(entry), ms: 10_000 });
		await goto(resolve('/'), { replaceState: true, invalidateAll: true });
	}
</script>

{#snippet switcher()}
	<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
{/snippet}

{#if data.me}
	<main class="page">
		<!-- The vehicle stays in view: a stop must not end up on the wrong one. -->
		<TopBar
			title={m.add_title()}
			onback={() => (form ? form.cancel() : back())}
			backLabel={m.action_cancel()}
			trailing={data.vehicles?.length ? switcher : undefined}
		/>
		{#if shown}
			<AddStop
				bind:this={form}
				userId={data.me.id}
				vehicle={shown}
				gone={vehicle === null}
				onsaved={saved}
				onkept={kept}
				oncancel={back}
			/>
		{:else if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
		{:else if data.vehicles.length === 0}
			<NoVehicle />
		{:else}
			<Notice tone="info">{m.stop_choose_vehicle()}</Notice>
			<Button onclick={(event) => vehicleSheet.show(event.currentTarget)}>
				{m.vehicle_choose()}
			</Button>
		{/if}
	</main>
{/if}
