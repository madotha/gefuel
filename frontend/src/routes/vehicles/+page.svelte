<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { activeVehicle, vehicleChoice } from '#lib/vehicles/vehicles.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo } from '#lib/nav.ts';
	import {
		Button,
		Cell,
		Icon,
		ListGroup,
		Notice,
		PlateBadge,
		StatusPill,
		TopBar
	} from '#lib/ui/index.ts';

	let { data } = $props();

	const back = backTo('/more');
	const notice = vehicleNotice.take();

	const defaultId = $derived(data.me?.default_vehicle_id);
	const rows = $derived((data.vehicles ?? []).map((vehicle) => vehicleChoice(vehicle, defaultId)));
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
					{#snippet badge()}{#if vehicle.plate}<PlateBadge {...vehicle.plate} />{/if}{/snippet}
					<Cell
						icon={vehicle.icon}
						slot
						label={vehicle.name}
						hint={vehicle.detail}
						below={vehicle.plate ? badge : undefined}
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
