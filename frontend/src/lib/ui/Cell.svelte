<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		label?: string;
		/** Right-aligned value; use `children` for richer content such as an input. */
		value?: string;
		children?: Snippet;
	}

	let { label, value, children }: Props = $props();
</script>

<li>
	{#if label}<span class="label">{label}</span>{/if}
	{#if children}
		{@render children()}
	{:else if value !== undefined}
		<span class="value">{value}</span>
	{/if}
</li>

<style>
	li {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		min-height: var(--tap);
		padding: var(--space-2) var(--space-4);
	}
	/* Hairline between cells, from the content edge (the cell padding) to the right edge,
	   drawn inside the cell so no row is shifted relative to the others. */
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.value {
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
		text-align: end;
	}
</style>
