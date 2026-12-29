<script lang="ts">
	import { hasBoard } from '#lib/dashboard/board.ts';
	import { invalidateAll } from '$app/navigation';
	import Dashboard from '#lib/dashboard/Dashboard.svelte';
	import Extras from '#lib/dashboard/Extras.svelte';
	import { costsOffered } from '#lib/costs/offered.ts';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { activeVehicle, activeVehicles, isArchived } from '#lib/vehicles/vehicles.ts';
	import { finderEnabled } from '#lib/finder/enabled.ts';
	import FinderRow from '#lib/finder/FinderRow.svelte';
	import PricesRow from '#lib/prices/PricesRow.svelte';
	import WaitingCard from '#lib/offline/WaitingCard.svelte';
	import Bell from '#lib/inbox/Bell.svelte';
	import { pricesEnabled } from '#lib/prices/enabled.ts';
	import { vehicleNotice } from '#lib/vehicles/notice.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { lastLogin } from '#lib/session.svelte.ts';
	import { Button, desktop, EmptyState, Notice, RowCard, TopBar } from '#lib/ui/index.ts';
	import { resolve } from '$app/paths';

	let { data } = $props();

	const notice = vehicleNotice.take();
	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
	const priced = $derived(data.vehicles !== null && data.me !== null && pricesEnabled(data.me));
	const finder = $derived(data.vehicles !== null && finderEnabled(data.me));
	/** Seen on one of the vehicles since the page opened. */
	let hasStop = $state(false);
	// On the desktop the rows that lead to stations and prices stand beside the last stops, with what belongs to the vehicle.
	const inside = $derived(desktop.current && vehicle !== null);
</script>

<!-- Without an account (server not reachable) the layout says what is wrong. -->
{#if data.me}
	{#snippet around()}
		<!-- The list of the statistics belongs to a vehicle, as each of them does. -->
		{#if vehicle}
			<RowCard
				icon="chart"
				label={m.stat_all_row()}
				line={m.stat_all_row_line()}
				href={resolve('/stats/all')}
			/>
			{#if hasBoard(data.me)}
				<RowCard
					icon="list"
					label={m.board_title()}
					line={m.board_row_line()}
					href={resolve('/settings/board')}
				/>
			{/if}
		{/if}
		{#if finder}<FinderRow />{/if}
		{#if priced}<PricesRow currency={vehicle?.currency} />{/if}
	{/snippet}
	<main class="page wide">
		<TopBar title={m.home_title()}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
			{#snippet end()}<Bell />{/snippet}
		</TopBar>
		<LookingStrip {vehicle} />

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
			{:else if vehicle === null && activeVehicles(data.vehicles).length === 0}
				<NoVehicle vehicles={data.vehicles} />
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
				{#key vehicle.id}<Dashboard
						{vehicle}
						dates={costsOffered(data.me) && !isArchived(vehicle)}
						onstops={() => (hasStop = true)}
						around={inside ? around : undefined}
					/>{/key}
			{/if}
			<!-- Under every state, also without a vehicle or a stop: it needs neither, and it is there from the first frame. -->
			{#if !inside}{@render around()}{/if}
			<!-- Last, so nothing moves when it comes. -->
			<Extras
				me={data.me}
				offline={data.offline}
				notice={notice !== '' || lastLogin.failedCodeAttempts > 0}
				{hasStop}
			/>
		</div>
	</main>
{/if}
