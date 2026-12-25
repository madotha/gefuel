<script lang="ts">
	import type { Snippet } from 'svelte';
	import { inGroup } from './Group.svelte';

	interface Props {
		/** Stable: an address can point to it. */
		id?: string;
		/** Heading above the group. */
		header?: string;
		/** Small note below the group. */
		footer?: string;
		/** At the end of the header's line, on the desktop: what can be done with the group. */
		actions?: Snippet;
		children: Snippet;
	}

	let { id, header, footer, actions, children }: Props = $props();

	const small = inGroup();
</script>

{#snippet heading()}
	<svelte:element this={small ? 'h3' : 'h2'} class={['title', { small }]}>{header}</svelte:element>
{/snippet}

<section {id}>
	{#if header && actions}
		<div class="line">
			{@render heading()}
			<div class="group-actions">{@render actions()}</div>
		</div>
	{:else if header}
		{@render heading()}
	{/if}
	<ul class="card">{@render children()}</ul>
	{#if footer}<p>{footer}</p>{/if}
</section>

<style>
	section {
		margin-block: var(--space-5) var(--space-4);
	}
	.title,
	p {
		padding-inline: var(--space-1);
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-1) var(--space-3);
		min-height: var(--tap);
		margin-bottom: var(--space-2);
	}
	.line .title {
		margin: 0;
	}
	.group-actions {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.title {
		margin: 0 0 var(--space-2);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
		overflow-wrap: anywhere;
	}
	.small {
		font-size: var(--text-callout);
		font-weight: 700;
		letter-spacing: 0;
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
