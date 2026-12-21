<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	interface Props {
		/**
		 * `error` and `warning` are announced at once (role="alert"), `info` politely. A warning
		 * asks to check something that may still be right, e.g. an unusual consumption.
		 */
		tone?: 'error' | 'warning' | 'info';
		children: Snippet;
	}

	let { tone = 'error', children }: Props = $props();
</script>

<div
	class={['notice', tone, tone !== 'warning' && 'card']}
	role={tone === 'info' ? 'status' : 'alert'}
>
	{#if tone !== 'info'}<Icon name="alert" size={20} />{/if}
	<p>{@render children()}</p>
</div>

<style>
	.notice {
		display: flex;
		align-items: flex-start;
		gap: 0.625rem;
		margin: var(--space-4) 0;
		padding: var(--space-3) var(--space-4);
		font-size: var(--text-callout);
	}
	p {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.error {
		color: var(--danger);
	}
	.warning {
		border-radius: var(--space-3);
		background: var(--warning-bg);
		color: var(--warning-text);
	}
	.info {
		color: var(--text-secondary);
	}
</style>
