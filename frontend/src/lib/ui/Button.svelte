<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';

	interface Props extends HTMLButtonAttributes {
		variant?: 'filled' | 'plain';
		children: Snippet;
	}

	let { variant = 'filled', type = 'button', children, ...rest }: Props = $props();
</script>

<button class={variant} {type} {...rest}>{@render children()}</button>

<style>
	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		min-height: var(--tap);
		min-width: var(--tap);
		padding: 0 var(--space-5);
		border: 0;
		border-radius: var(--radius);
		font-weight: 600;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.filled {
		background: var(--accent);
		color: var(--on-accent);
	}
	.plain {
		/* Text on the content edge of a list group (same inset as a cell). */
		padding-inline: var(--space-4);
		background: transparent;
		color: var(--accent);
	}
	button:active {
		opacity: 0.7;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
