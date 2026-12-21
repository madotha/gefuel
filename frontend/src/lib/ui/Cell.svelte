<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		label?: string;
		/** Small text below the label. */
		hint?: string;
		/** A second small line. */
		note?: string;
		/** Right-aligned value; use `children` for richer content such as an input. */
		value?: string;
		icon?: IconName;
		/** The whole row is a link (with a chevron). The caller passes a resolved address. */
		href?: string;
		/** The whole row is a button: with its value in the accent colour, else with a chevron. */
		onclick?: (event: MouseEvent) => void;
		children?: Snippet;
	}

	let { label, hint, note, value, icon, href, onclick, children }: Props = $props();
</script>

{#snippet content()}
	{#if icon}<span class="icon"><Icon name={icon} size={22} /></span>{/if}
	{#if label}
		<span class="label">
			<span>{label}</span>
			{#if hint}<span class="hint">{hint}</span>{/if}
			{#if note}<span class="hint">{note}</span>{/if}
		</span>
	{/if}
	{#if children}
		{@render children()}
	{:else if value !== undefined}
		<span class="value">{value}</span>
	{/if}
{/snippet}

<li>
	{#if href !== undefined}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
		<a class="row" {href}>
			{@render content()}
			<span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
		</a>
	{:else if onclick}
		<button type="button" class="row" {onclick}>
			{@render content()}
			{#if value === undefined && !children}
				<span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
			{/if}
		</button>
	{:else}
		<div class="row">{@render content()}</div>
	{/if}
</li>

<style>
	li {
		position: relative;
	}
	.row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: var(--space-1) var(--space-3);
		width: 100%;
		min-height: 3.25rem;
		padding: var(--space-2) var(--space-4);
	}
	a.row,
	button.row {
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: start;
		text-decoration: none;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.row:has(> .chevron) {
		flex-wrap: nowrap;
	}
	a.row:active,
	button.row:active {
		background: var(--tint);
	}
	/* Inside the row: the list clips what is outside. */
	.row:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	/* Hairline between cells, from the content edge (the cell padding) to the right edge,
	   drawn inside the cell so no row is shifted relative to the others. */
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.icon {
		display: flex;
		color: var(--accent-text);
	}
	.label {
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.icon + .label {
		flex: 1;
	}
	.hint {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.value {
		min-width: 0;
		margin-inline-start: auto;
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
		text-align: end;
		overflow-wrap: anywhere;
	}
	button.row .value {
		color: var(--accent-text);
	}
	.chevron {
		display: flex;
		color: var(--text-secondary);
	}
</style>
