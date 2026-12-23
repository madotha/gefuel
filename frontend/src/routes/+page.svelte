<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import Dashboard from '#lib/dashboard/Dashboard.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { activeVehicle } from '#lib/vehicles/vehicles.ts';
	import PricesRow from '#lib/prices/PricesRow.svelte';
	import WaitingCard from '#lib/offline/WaitingCard.svelte';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, EmptyState, Notice, TopBar } from '#lib/ui/index.ts';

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
			<WaitingCard />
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
			{:else}
				{#key vehicle.id}<Dashboard {vehicle} />{/key}
			{/if}
			<!-- Under every state, also without a vehicle or a stop: it needs neither, and it is there from the first frame. -->
			{#if data.vehicles !== null && pricesEnabled(data.me)}<PricesRow
					currency={vehicle?.currency}
				/>{/if}
		</div>
	</main>
{/if}
