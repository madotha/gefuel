<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		icon: IconName;
		label: string;
		value: string;
		unit?: string;
		/** Below the value: the period, or what is missing for a value. */
		note?: string;
		/** The tile's name for screen readers where the label is shortened ("Ø ..."). */
		spokenLabel?: string;
		/** Read instead of a value that says nothing aloud, e.g. a dash. */
		spokenValue?: string;
	}

	let { icon, label, value, unit, note, spokenLabel, spokenValue }: Props = $props();
	const id = $props.id();
</script>

<!-- Put tiles into a .tiles grid (app.css): two columns, one with very large text. -->
<div class="card tile" role="group" aria-labelledby="{id}-label">
	<span class="label">
		<Icon name={icon} size={16} />
		{#if spokenLabel}
			<span aria-hidden="true">{label}</span>
			<span class="visually-hidden" id="{id}-label">{spokenLabel}</span>
		{:else}
			<span id="{id}-label">{label}</span>
		{/if}
	</span>
	<span class="main">
		{#if spokenValue}
			<span class="number" aria-hidden="true">{value}</span>
			<span class="visually-hidden">{spokenValue}</span>
		{:else}
			<span class={['number', value.length > 6 && 'long', value.length > 8 && 'longer']}>
				{value}
			</span>
		{/if}
		{#if unit}<span class="unit">{unit}</span>{/if}
	</span>
	{#if note}<span class="note">{note}</span>{/if}
</div>

<style>
	.tile {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		min-width: 0;
		padding: 0.875rem var(--space-4);
	}
	.label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		font-size: var(--text-footnote);
		font-weight: 600;
		color: var(--accent-text);
	}
	.main {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 0.3125rem;
	}
	.number {
		font-size: var(--number-tile);
	}
	/* "1'234.50" and "123'456.00": smaller instead of wider than the tile. */
	.long {
		font-size: calc(var(--number-tile) * 0.8);
	}
	.longer {
		font-size: calc(var(--number-tile) * 0.62);
	}
	.unit {
		font-size: var(--text-callout);
		font-weight: 500;
		color: var(--text-secondary);
	}
	.note {
		margin-top: calc(-1 * var(--space-1));
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
