<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import IconSlot from './IconSlot.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		/** Stable: an address can point to it. */
		id?: string;
		label?: string;
		/** Small text below the label. */
		hint?: string;
		/** Below the small text, e.g. a badge. */
		below?: Snippet;
		/** Right-aligned value; use `children` for richer content such as an input. */
		value?: string;
		icon?: IconName;
		/** The icon stands on a tinted square, as in the lists of vehicles. */
		tinted?: boolean;
		/** That square is grey. */
		quiet?: boolean;
		/** The whole row is a link (with a chevron). The caller passes a resolved address. */
		href?: string;
		/** The link leaves the app, in a new tab: what a screen reader hears about that. */
		external?: string;
		/** That link was followed. */
		onfollow?: () => void;
		/** The whole row is a button: with its value in the accent colour, else with a chevron. */
		onclick?: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
		/** The button opens a dialog. */
		popup?: boolean;
		children?: Snippet;
	}

	let {
		id,
		label,
		hint,
		below,
		value,
		icon,
		tinted = false,
		quiet = false,
		href,
		external,
		onfollow,
		onclick,
		popup = false,
		children
	}: Props = $props();
</script>

{#snippet content()}
	{#if icon}
		<span class="icon">
			{#if tinted}<IconSlot name={icon} {quiet} />{:else}<Icon name={icon} size={22} />{/if}
		</span>
	{/if}
	{#if label}
		<span class="label">
			<span>{label}</span>
			{#if hint}<span class="hint">{hint}</span>{/if}
			{#if below}<span class="below">{@render below()}</span>{/if}
		</span>
	{/if}
	{#if children}
		{@render children()}
	{:else if value !== undefined}
		<span class="value">{value}</span>
	{/if}
{/snippet}

<li {id}>
	{#if href !== undefined && external !== undefined}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an address outside the app -->
		<a class="row" {href} target="_blank" rel="noopener noreferrer" onclick={onfollow}>
			{@render content()}
			<!-- Read after the visible text, so the name still contains it. -->
			<span class="visually-hidden">{external}</span>
			<span class="chevron out"><Icon name="external" size={20} weight={2.4} /></span>
		</a>
	{:else if href !== undefined}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
		<a class="row" {href}>
			{@render content()}
			<span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
		</a>
	{:else if onclick}
		<button type="button" class="row" aria-haspopup={popup ? 'dialog' : undefined} {onclick}>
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
	.below {
		display: flex;
		min-width: 0;
		margin-top: 0.3125rem;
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
	.out {
		color: var(--accent-text);
	}
</style>
