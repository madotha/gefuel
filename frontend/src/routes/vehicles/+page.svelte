<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { activeVehicle, vehicleChoice } from '#lib/vehicles/vehicles.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import { Button, Cell, Icon, ListGroup, Notice, StatusPill, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');
	const notice = vehicleNotice.take();
	// A plate stays on one line.
	const NBSP = '\u00a0';

	const defaultId = $derived(data.me?.default_vehicle_id);
	const rows = $derived(
		(data.vehicles ?? []).map((vehicle) => ({
			...vehicleChoice(vehicle, defaultId),
			plates: vehicle.plates.map((plate) => plate.plate.replaceAll(' ', NBSP)).join(', ')
		}))
	);
	const undecided = $derived(
		(data.vehicles?.length ?? 0) > 1 && !activeVehicle(data.vehicles, defaultId)
	);
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.vehicles_title()} onback={back} backLabel={m.action_back()} />
		{#if notice}<Notice tone="info">{notice}</Notice>{/if}
		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else if data.vehicles.length === 0}
			<NoVehicle />
		{:else}
			<ListGroup footer={undecided ? m.vehicles_no_default() : undefined}>
				{#each rows as vehicle (vehicle.id)}
					<Cell
						icon={vehicle.icon}
						label={vehicle.name}
						hint={vehicle.detail}
						note={vehicle.plates || undefined}
						href={resolve('/vehicles/[id]', { id: vehicle.id })}
					>
						{#if vehicle.badge}<StatusPill kind="value">{vehicle.badge}</StatusPill>{/if}
					</Cell>
				{/each}
			</ListGroup>
			<Button size="large" href={resolve('/vehicles/new')}>
				<Icon name="plus" size={20} weight={2.6} />
				{m.vehicle_add()}
			</Button>
		{/if}
	</main>
{/if}
