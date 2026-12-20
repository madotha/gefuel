<script lang="ts">
	import type { Snippet } from 'svelte';

	interface Props {
		/** `error` is announced at once (role="alert"); `info` politely. */
		tone?: 'error' | 'info';
		children: Snippet;
	}

	let { tone = 'error', children }: Props = $props();
</script>

<p class={tone} role={tone === 'error' ? 'alert' : 'status'}>{@render children()}</p>

<style>
	p {
		margin: var(--space-4) 0;
		padding: var(--space-3) var(--space-4);
		border-radius: var(--radius);
		background: var(--surface);
		font-size: var(--text-footnote);
	}
	.error {
		color: var(--danger);
	}
	.info {
		color: var(--text-secondary);
	}
</style>
