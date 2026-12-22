<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, Icon, IconSlot } from '#lib/ui/index.ts';
	import { kindSheet } from './sheet.svelte.ts';
	import { vehicleIcon, vehicleKindName } from './vehicles.ts';

	let { value, error }: { value: string; error?: string } = $props();
</script>

<!-- The row in the form; it opens KindSheet, which stands outside the list. -->
<Cell
	label={m.vehicle_type()}
	hint={error}
	popup
	onclick={(event) => kindSheet.show(event.currentTarget)}
>
	<span class="chosen">
		<IconSlot name={vehicleIcon(value)} />
		<span class="name">{vehicleKindName(value)}</span>
		<span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
	</span>
</Cell>

<style>
	/* Next to the label, or below it when both do not fit. */
	.chosen {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		flex: 1 1 11rem;
		gap: var(--space-3);
		min-width: 0;
	}
	.name {
		min-width: 0;
		font-weight: 600;
		overflow-wrap: anywhere;
	}
	.chevron {
		display: flex;
		color: var(--text-secondary);
	}
</style>
