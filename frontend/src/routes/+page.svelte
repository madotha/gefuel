<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { activeVehicle, canLog } from '#lib/vehicles/vehicles.ts';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, EmptyState, Icon, Notice, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const notice = vehicleNotice.take();
	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
</script>

<!-- Without an account (server not reachable) the layout says what is wrong. -->
{#if data.me}
	<main class="page">
		<TopBar title={m.home_title()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>

		{#if lastLogin.failedCodeAttempts > 0}
			<Notice>
				{m.home_failed_code_attempts({ count: String(lastLogin.failedCodeAttempts) })}
			</Notice>
		{/if}

		{#if notice}<Notice tone="info">{notice}</Notice>{/if}

		<div class="stack">
			{#if data.vehicles === null}
				<Notice>{m.vehicles_load_failed()}</Notice>
				<div><Button onclick={() => invalidateAll()}>{m.action_retry()}</Button></div>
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
			{:else if canLog(vehicle)}
				<!-- There is no API for fuel stops yet, so every vehicle is in this state. The labelled
				     button belongs to it: with the first stop only the add button remains. -->
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.home_first_stop_text({ vehicle: vehicle.name })}
				>
					{#snippet action()}
						<Button variant="light" size="large" href={resolve('/add')}>
							<Icon name="plus" size={20} weight={2.6} />
							{m.nav_add()}
						</Button>
					{/snippet}
				</EmptyState>
			{:else}
				<EmptyState
					title={m.home_first_stop_title()}
					text={m.home_first_stop_read_only({ vehicle: vehicle.name })}
				/>
			{/if}
		</div>
	</main>
{/if}
