<script lang="ts" module>
	import { getContext, setContext } from 'svelte';

	const KEY = Symbol('group');
	/** Whether this component stands in a group: its own heading is then one level lower. */
	export const inGroup = (): boolean => getContext(KEY) === true;
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';

	/** What belongs together on a long page, under one heading. The lists in it keep theirs, smaller. */
	interface Props {
		/** Stable: an address can point to it. */
		id: string;
		title: string;
		/** Small, at the end of the heading's line. */
		note?: string;
		children: Snippet;
	}

	let { id, title, note, children }: Props = $props();
	setContext(KEY, true);
</script>

<section {id} class="group">
	<div class="head">
		<h2>{title}</h2>
		{#if note}<span>{note}</span>{/if}
	</div>
	{@render children()}
</section>

<style>
	.group {
		min-width: 0;
		margin-block: var(--space-6);
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
	}
	h2 {
		min-width: 0;
		font-size: 1.375rem;
		font-weight: 800;
		line-height: 1.2;
		letter-spacing: -0.015em;
		overflow-wrap: anywhere;
	}
	span {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	/* The first list stands right below the heading. */
	.head + :global(section),
	.head + :global(form > section),
	.head + :global(.columns > div:first-child > form > section) {
		margin-top: 0;
	}
</style>
