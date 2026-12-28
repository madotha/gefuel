<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { m } from '#lib/paraglide/messages.js';
	import Costs from '#lib/costs/Costs.svelte';
	import { mayAdd } from '#lib/plans/offered.ts';
	import { newPlan } from '#lib/plans/open.svelte.ts';
	import { planList } from '#lib/plans/plans.svelte.ts';
	import YearChoice from '#lib/costs/YearChoice.svelte';
	import { Button, EmptyState, Icon, Notice, TopBar } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, activeVehicles } from '#lib/vehicles/vehicles.ts';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';

	let { data } = $props();

	let years = $state.raw<number[]>([]);
	let shown = $state<number | null>(null);

	const vehicle = $derived(activeVehicle(data.vehicles, data.me?.default_vehicle_id));
</script>

{#snippet choice()}{#if vehicle}<YearChoice {years} {shown} />{/if}{/snippet}
{#snippet tools()}
	<div class="tools">
		{@render choice()}
		{#if vehicle && mayAdd(data.me, vehicle) && (planList.of(vehicle.id)?.length ?? 0) > 0}
			{#each [{ kind: 'task' as const, word: m.plan_word() }, { kind: 'contract' as const, word: m.contract_word() }] as { kind, word } (kind)}
				<Button
					variant="tinted"
					aria-haspopup="dialog"
					onclick={(event) => newPlan(vehicle.id, kind, event.currentTarget)}
				>
					<Icon name="plus" size={18} weight={2.6} />
					{word}
				</Button>
			{/each}
		{/if}
	</div>
{/snippet}

{#if data.me}
	<main class="page wide">
		<TopBar title={m.nav_costs()} aside={choice} action={tools}>
			{#snippet leading()}
				<VehicleSwitcher vehicles={data.vehicles} defaultId={data.me?.default_vehicle_id} />
			{/snippet}
		</TopBar>
		<LookingStrip {vehicle} />
		{#if data.vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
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
			{#key vehicle.id}
				<Costs
					me={data.me}
					{vehicle}
					onyears={(all, year) => {
						years = all;
						shown = year;
					}}
				/>
			{/key}
		{/if}
	</main>
{/if}

<style>
	.tools {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-2) var(--space-3);
	}
</style>
