<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	/** One line of its own on the dashboard that leads somewhere: always of the same size, whatever it opens. */
	interface Props {
		icon: IconName;
		label: string;
		line: string;
		/** The caller passes a resolved address, or one outside the app. */
		href: string;
		/** The address is outside the app: what the button says, and what a screen reader hears about it. */
		external?: { action: string; opens: string };
	}

	let { icon, label, line, href, external }: Props = $props();
</script>

{#snippet body()}
	<span class="text">
		<span class="label"><Icon name={icon} size={16} weight={2.2} />{label}</span>
		<span class="line">{line}</span>
	</span>
	<span class="action">
		{#if external}{external.action}{/if}
		<Icon name={external ? 'external' : 'right'} size={external ? 20 : 16} weight={2.4} />
	</span>
{/snippet}

<!-- eslint-disable svelte/no-navigation-without-resolve -- the caller resolves it -->
{#if external}
	<a class="row card" {href} target="_blank" rel="noopener noreferrer">
		{@render body()}
		<!-- Read after the visible text, so the name still contains it. -->
		<span class="visually-hidden">{external.opens}</span>
	</a>
{:else}
	<a class="row card" {href}>{@render body()}</a>
{/if}

<!-- eslint-enable svelte/no-navigation-without-resolve -->

<style>
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: 4rem;
		padding: var(--space-2) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	.row:active {
		background: var(--tint);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 3px;
		min-width: 0;
	}
	.label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		color: var(--accent-text);
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	.line {
		font-size: var(--text-body);
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.action {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 600;
	}
</style>
