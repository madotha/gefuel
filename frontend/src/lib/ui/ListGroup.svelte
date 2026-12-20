<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		/** Small caption above the group. */
		header?: string;
		/** Small note below the group. */
		footer?: string;
		children: Snippet;
	}

	let { header, footer, children }: Props = $props();
</script>

<section>
	{#if header}<h2>{header}</h2>{/if}
	<ul>{@render children()}</ul>
	{#if footer}<p>{footer}</p>{/if}
</section>

<style>
	section {
		margin-block: var(--space-5);
	}
	h2,
	p {
		padding-inline: var(--space-4);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	h2 {
		margin-bottom: var(--space-2);
		font-weight: 400;
		text-transform: uppercase;
	}
	p {
		margin-top: var(--space-2);
	}
	/* Grouped inset list: rounded surface, hairline separators between cells. */
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		background: var(--surface);
		border-radius: var(--radius);
		overflow: hidden;
	}
	ul :global(> li + li) {
		border-top: 0.5px solid var(--separator);
		margin-inline-start: var(--space-4);
	}
</style>
