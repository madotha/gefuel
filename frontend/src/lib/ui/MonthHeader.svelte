<script lang="ts">
	interface Props {
		title: string;
		/** E.g. "3 stops"; left out while it is not known. */
		count?: string;
		/** The month's total with its currency. */
		total?: string;
	}

	let { title, count, total }: Props = $props();
</script>

<div>
	<h2>{title}</h2>
	{#if count && total}<p>{count} · <strong>{total}</strong></p>{/if}
</div>

<style>
	div {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
		margin: var(--space-4) 0 var(--space-2);
		padding-inline: var(--space-1);
	}
	h2 {
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	p {
		font-size: 0.875rem;
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
	}
	strong {
		color: var(--text);
		font-weight: 600;
	}
</style>
