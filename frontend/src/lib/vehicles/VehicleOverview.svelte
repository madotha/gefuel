<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Me, Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import {
		Button,
		Cell,
		desktop,
		Icon,
		ListGroup,
		Notice,
		PlateBadge,
		StatusPill,
		TopBar
	} from '#lib/ui/index.ts';
	import ReminderDefaults from '#lib/plans/ReminderDefaults.svelte';
	import PushSettings from '#lib/push/PushSettings.svelte';
	import ChannelSettings from '#lib/channels/ChannelSettings.svelte';
	import { vehicleNotice } from './notice.ts';
	import NoVehicle from './NoVehicle.svelte';
	import VehicleDefaults from './VehicleDefaults.svelte';
	import { activeVehicle, vehicleChoice, vehicleRow } from './vehicles.ts';

	/** The user's vehicles: the page /vehicles, and on the desktop also what "More" opens on. */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		onback?: () => void;
	}

	let { me, vehicles, onback }: Props = $props();

	const notice = vehicleNotice.take();

	const defaultId = $derived(me.default_vehicle_id);
	const undecided = $derived((vehicles?.length ?? 0) > 1 && !activeVehicle(vehicles, defaultId));
</script>

{#snippet add()}
	<Button href={resolve('/vehicles/new')}>
		<Icon name="plus" size={18} weight={2.6} />
		{m.vehicle_add()}
	</Button>
{/snippet}

<main class="page">
	<TopBar
		title={m.vehicles_title()}
		{onback}
		backLabel={m.action_back()}
		section
		action={vehicles && vehicles.length > 0 ? add : undefined}
	/>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if vehicles === null}
		<Notice>{m.vehicles_load_failed()}</Notice>
		<div class="actions">
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		</div>
	{:else if vehicles.length === 0}
		<NoVehicle />
	{:else}
		<ListGroup footer={undecided ? m.vehicles_no_default() : undefined}>
			{#if desktop.current}
				{#each vehicles.map((vehicle) => vehicleRow(vehicle, defaultId)) as row (row.id)}
					<Cell
						icon={row.icon}
						slot
						label={row.name}
						hint={row.detail}
						href={resolve('/vehicles/[id]', { id: row.id })}
					>
						<span class="end">
							{#if row.plate}<PlateBadge {...row.plate} />{/if}
							{#if row.isDefault}<StatusPill kind="value">{m.vehicle_default()}</StatusPill>{/if}
							{#if row.badge}
								<StatusPill kind={row.readOnly ? 'partial' : 'value'}>{row.badge}</StatusPill>
							{/if}
						</span>
					</Cell>
				{/each}
			{:else}
				{#each vehicles.map((vehicle) => vehicleChoice(vehicle, defaultId)) as row (row.id)}
					{#snippet badge()}{#if row.plate}<PlateBadge {...row.plate} />{/if}{/snippet}
					<Cell
						icon={row.icon}
						slot
						label={row.name}
						hint={row.detail}
						below={row.plate ? badge : undefined}
						href={resolve('/vehicles/[id]', { id: row.id })}
					>
						{#if row.badge}<StatusPill kind="value">{row.badge}</StatusPill>{/if}
					</Cell>
				{/each}
			{/if}
		</ListGroup>
		{#if !desktop.current}
			<Button size="large" href={resolve('/vehicles/new')}>
				<Icon name="plus" size={20} weight={2.6} />
				{m.vehicle_add()}
			</Button>
		{/if}
	{/if}
	{#if desktop.current}
		<!-- On the phone they are in the settings. -->
		<VehicleDefaults {me} {vehicles} title={m.defaults_title()} />
		<ReminderDefaults {me} />
		<PushSettings {me} />
		<ChannelSettings {me} />
	{/if}
</main>

<style>
	.end {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-3);
		min-width: 0;
		max-width: 50%;
	}
</style>
