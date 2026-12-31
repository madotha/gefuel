<script lang="ts" module>
	/** Opened once, it stays open: "Back" from one of its vehicles leads to it again. */
	let kept = $state(false);
</script>

<script lang="ts">
	import { resolve } from '$app/paths';
	import type { Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, Disclosure } from '#lib/ui/index.ts';
	import { archiveLine } from './archive.ts';
	import { vehicleIcon } from './vehicles.ts';

	/** Below the vehicles in use: those in the archive, folded away. */
	interface Props {
		vehicles: Vehicle[];
		/** There is no other vehicle: nothing to fold it away for. */
		alone: boolean;
	}

	let { vehicles, alone }: Props = $props();

	let folded = $state(false);
	const open = $derived(alone ? !folded : kept);
</script>

<div class="card">
	<Disclosure
		label={m.archive_count({ count: String(vehicles.length) })}
		bind:open={
			() => open,
			(next) => {
				kept = next;
				folded = !next;
			}
		}
	>
		<ul aria-label={m.archive_title()}>
			{#each vehicles as vehicle (vehicle.id)}
				<Cell
					icon={vehicleIcon(vehicle.vehicle_kind)}
					tinted
					quiet
					label={vehicle.name}
					hint={archiveLine(vehicle)}
					href={resolve('/vehicles/[id]', { id: vehicle.id })}
				/>
			{/each}
		</ul>
	</Disclosure>
</div>

<style>
	.card {
		margin-block: var(--space-5) var(--space-4);
		overflow: hidden;
	}
	ul {
		margin: 0;
		padding: 0;
		border-top: 0.5px solid var(--separator);
		list-style: none;
	}
</style>
