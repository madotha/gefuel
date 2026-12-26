<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';

	interface Props {
		/**
		 * `value`: a result such as the consumption, or a role; `partial`: no result yet (partial
		 * fill), or a role that may only read; `pending`: waits for something (not synced yet);
		 * `attention`: someone has to do something; `soon`: before long; `strong`: stands out from the others (the owner).
		 */
		kind: 'value' | 'partial' | 'pending' | 'attention' | 'soon' | 'strong';
		children: Snippet;
	}

	let { kind, children }: Props = $props();
</script>

<span class={['pill', kind]}>
	{#if kind === 'pending'}<Icon name="cloud-off" size={15} weight={2.4} />{/if}
	{#if kind === 'attention'}<Icon name="alert" size={15} weight={2.4} />{/if}
	<span>{@render children()}</span>
</span>

<style>
	.pill {
		display: inline-flex;
		align-items: center;
		min-width: 0;
		overflow-wrap: anywhere;
		gap: 0.3125rem;
		max-width: 100%;
		padding: 0.1875rem 0.625rem;
		border: 1px solid transparent;
		border-radius: var(--radius-pill);
		font-size: var(--text-footnote);
		font-weight: 700;
	}
	.value {
		background: var(--tint);
		color: var(--accent-text);
	}
	.partial {
		border-color: var(--outline);
		color: var(--text-secondary);
	}
	.strong {
		background: var(--accent-text);
		color: var(--on-accent);
	}
	.attention {
		border-color: var(--danger);
		color: var(--danger);
	}
	.soon,
	.pending {
		background: var(--warning-bg);
		color: var(--warning-text);
	}
</style>
