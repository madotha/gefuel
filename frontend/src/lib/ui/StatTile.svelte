<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		icon: IconName;
		label: string;
		value: string;
		unit?: string;
	}

	let { icon, label, value, unit }: Props = $props();
</script>

<!-- Put tiles into a .tiles grid (app.css): two columns, one with very large text. -->
<div class="card tile">
	<span class="label"><Icon name={icon} size={16} />{label}</span>
	<span class="main">
		<span class="number">{value}</span>
		{#if unit}<span class="unit">{unit}</span>{/if}
	</span>
</div>

<style>
	.tile {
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
	.unit {
		font-size: var(--text-callout);
		font-weight: 500;
		color: var(--text-secondary);
	}
</style>
