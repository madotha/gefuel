<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { HTMLButtonAttributes } from 'svelte/elements';

	interface Props extends HTMLButtonAttributes {
		/**
		 * `filled`: the main action; `outline`: a second choice of the same weight; `tinted`:
		 * everything next to the main action; `plain`: text only; `light`: the main action on an
		 * accent surface (hero card, form footer), `ghost`: a second one next to it; `danger`: deletes something.
		 */
		variant?: 'filled' | 'outline' | 'tinted' | 'plain' | 'light' | 'ghost' | 'danger';
		/** `large`: the one main action of a card or form footer, over the full width. */
		size?: 'normal' | 'large';
		/** Renders a link that looks like the button. The caller passes a resolved address. */
		href?: string;
		/** The link leaves the app, in a new tab: what a screen reader hears about that. */
		external?: string;
		children: Snippet;
	}

	let {
		variant = 'filled',
		size = 'normal',
		type = 'button',
		href,
		external,
		children,
		...rest
	}: Props = $props();
</script>

{#if href !== undefined && external !== undefined}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
	<a class={['give', variant, size]} {href} target="_blank" rel="noopener noreferrer">
		{@render children()}
		<!-- Read after the visible text, so the name still contains it. -->
		<span class="visually-hidden">{external}</span>
	</a>
{:else if href !== undefined}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class={['give', variant, size]} {href}>{@render children()}</a>
{:else}
	<button class={['give', variant, size]} {type} {...rest}>{@render children()}</button>
{/if}

<style>
	button,
	a {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: var(--space-2);
		min-height: 3rem;
		min-width: var(--tap);
		max-width: 100%;
		/* Long words with very large text break instead of leaving the window. */
		overflow-wrap: anywhere;
		padding: var(--space-2) var(--space-5);
		border: 0;
		border-radius: var(--radius-button);
		font-weight: 700;
		text-align: center;
		text-decoration: none;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.large {
		width: 100%;
		min-height: var(--button-large);
	}
	.filled {
		background: linear-gradient(180deg, var(--button-from), var(--action-to));
		color: var(--on-accent);
		box-shadow: var(--shadow-button);
	}
	.outline {
		/* The second choice next to a filled button: same size, no fill. */
		background: transparent;
		color: var(--accent-text);
		box-shadow: inset 0 0 0 1.5px var(--accent-text);
	}
	.tinted {
		min-height: var(--tap);
		padding-inline: var(--space-4);
		background: var(--tint);
		color: var(--accent-text);
		font-weight: 600;
	}
	.plain {
		min-height: var(--tap);
		padding-inline: var(--space-4);
		background: transparent;
		color: var(--accent-text);
		font-weight: 600;
	}
	.light {
		background: #ffffff;
		color: var(--on-hero-button);
		box-shadow: var(--shadow-button-light);
	}
	.ghost {
		background: transparent;
		color: var(--on-hero);
		box-shadow: inset 0 0 0 1.5px var(--hero-edge);
	}
	/* A solid surface: the same contrast on the page and on the sheet's glass. */
	.danger {
		background: var(--surface);
		color: var(--danger);
		box-shadow: inset 0 0 0 1.5px var(--danger);
	}
	button:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}
</style>
