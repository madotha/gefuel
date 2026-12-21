<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		/** Heading above the group. */
		header?: string;
		/** Small note below the group. */
		footer?: string;
		children: Snippet;
	}

	let { header, footer, children }: Props = $props();
</script>

<section>
	{#if header}<h2>{header}</h2>{/if}
	<ul class="card">{@render children()}</ul>
	{#if footer}<p>{footer}</p>{/if}
</section>

<style>
	section {
		margin-block: var(--space-5) var(--space-4);
	}
	h2,
	p {
		padding-inline: var(--space-1);
	}
	h2 {
		margin-bottom: var(--space-2);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	p {
		margin-top: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	/* Grouped inset list: one card; the hairline separators are drawn by Cell. */
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
</style>
