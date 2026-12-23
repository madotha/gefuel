<script lang="ts">
	import type { Release } from './news.ts';

	/** The lines of one release. */
	let { release }: { release: Release } = $props();
</script>

<ul>
	{#each release.lines as line (line.title)}
		<li><strong>{line.title()}:</strong> {line.text()}</li>
	{/each}
</ul>

<style>
	ul {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		margin: 0;
		padding-inline-start: 1.25rem;
	}
	li {
		overflow-wrap: anywhere;
	}
	li::marker {
		color: var(--accent-text);
	}
</style>
