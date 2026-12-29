<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import { invalidateAll } from '$app/navigation';
	import type { Me, Vehicle } from '#lib/api/client.ts';
	import { backTo } from '#lib/nav.ts';
	import type { TabPath } from '#lib/shell.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, EmptyState, Notice, TopBar } from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { activeVehicle, activeVehicles } from '#lib/vehicles/vehicles.ts';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';

	/** A page below a tab ("Costs" if nothing else is said), about the vehicle that is shown; the vehicle can be changed at its top. */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		title: string;
		/** The tab it lies below; "Back" leads there when the page was not opened from another one. */
		parent?: TabPath;
		/** Pages below the tabs that may open this one: "Back" leads to them too. */
		from?: string[];
		/** On the desktop as wide as the pages with cards side by side. */
		wide?: boolean;
		/** On the phone at the end of the title's line. */
		aside?: Snippet;
		/** On the desktop at the end of the title's line. */
		action?: Snippet<[vehicle: Vehicle]>;
		content: Snippet<[vehicle: Vehicle]>;
	}

	let {
		me,
		vehicles,
		title,
		parent = '/costs',
		from,
		wide = false,
		aside,
		action,
		content
	}: Props = $props();

	const back = backTo(
		untrack(() => parent),
		untrack(() => ({ from }))
	);
	const vehicle = $derived(activeVehicle(vehicles, me.default_vehicle_id));
</script>

{#snippet switcher()}
	<VehicleSwitcher {vehicles} defaultId={me.default_vehicle_id} />
{/snippet}
{#snippet end()}{#if vehicle && action}{@render action(vehicle)}{/if}{/snippet}

<main class={['page', { wide }]}>
	<TopBar
		{title}
		onback={back}
		backLabel={m.action_back()}
		{aside}
		trailing={desktop.current ? undefined : switcher}
		action={action ? end : undefined}
	/>
	<LookingStrip {vehicle} />
	{#if vehicles === null}
		<Notice>{m.vehicles_load_failed()}</Notice>
		<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
	{:else if vehicle === null && activeVehicles(vehicles).length === 0}
		<NoVehicle {vehicles} />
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
		{#key vehicle.id}{@render content(vehicle)}{/key}
	{/if}
</main>
