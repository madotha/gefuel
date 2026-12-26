<script lang="ts">
	import type { Snippet } from 'svelte';
	import IconSlot from './IconSlot.svelte';
	import type { IconName } from './icons.ts';
	import { longPress } from './press.ts';
	import StatusPill from './StatusPill.svelte';
	import SwipeRow, { type SwipeAction } from './SwipeRow.svelte';

	interface Props {
		/** The stop's page. The caller passes a resolved address. Null: the row opens nothing, it is there to be ticked. */
		href: string | null;
		/** Without an address, before the text: the checkbox, which takes the whole row (SelectBox with `row`). */
		lead?: Snippet;
		/** With an address: what a swipe to the left uncovers. */
		swipe?: SwipeAction;
		/** With an address: a finger rests on the row, which then opens nothing. */
		onhold?: () => void;
		/** Before the text, where rows of different kinds stand among each other. */
		icon?: IconName;
		/** Amount paid, formatted, and its currency. */
		amount: string;
		currency: string;
		/** Second line, left: litres and price per litre, or what a cost was for. */
		detail: string;
		date: string;
		/** One pill: the consumption, the kind of a cost, "partial fill", "not synced yet", or "check". */
		status?: { kind: 'value' | 'partial' | 'pending' | 'attention'; text: string };
	}

	let { href, lead, swipe, onhold, icon, amount, currency, detail, date, status }: Props = $props();

	const hold = (link: HTMLElement) => longPress(link, () => onhold?.());
</script>

{#snippet text()}
	<span class="line">
		<span class="number amount">{amount} <span class="currency">{currency}</span></span>
		{#if status}<StatusPill kind={status.kind}>{status.text}</StatusPill>{/if}
	</span>
	<span class="line small"><span>{detail}</span><span>{date}</span></span>
{/snippet}

{#snippet link()}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class={['entry', { holds: onhold !== undefined, 'with-icon': icon }]} {href} {@attach hold}>
		{#if icon}<span class="icon"><IconSlot name={icon} /></span>{/if}
		<span class="text">{@render text()}</span>
	</a>
{/snippet}

<li>
	{#if href === null}
		<div class="choice">
			<span class="lead">{@render lead?.()}</span>
			{#if icon}<span class="icon"><IconSlot name={icon} /></span>{/if}
			<div class="text">{@render text()}</div>
		</div>
	{:else if swipe}
		<SwipeRow action={swipe}>{@render link()}</SwipeRow>
	{:else}
		{@render link()}
	{/if}
</li>

<style>
	li {
		position: relative;
	}
	li:not(:first-child)::before {
		content: '';
		z-index: 1;
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.text {
		display: flex;
		flex-direction: column;
		flex: 1;
		gap: var(--space-1);
		min-width: 0;
	}
	.entry {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-3) var(--space-4);
		color: var(--text);
		text-decoration: none;
	}
	/* Smaller than in other lists: the pill and the day keep their place beside the text on the narrowest phone. */
	.with-icon {
		gap: var(--space-2);
		padding-inline: var(--space-3);
	}
	.icon {
		display: flex;
		flex: none;
	}
	.icon > :global(span) {
		width: min(1.75rem, 12vw);
	}
	/* A finger that rests on it selects the stop, not its text, and shows no picture of the page behind the link. */
	.holds {
		-webkit-touch-callout: none;
		-webkit-user-select: none;
		user-select: none;
	}
	.choice {
		display: flex;
		align-items: center;
	}
	.choice .icon {
		margin-inline-end: var(--space-2);
	}
	.choice .text {
		padding: var(--space-3) var(--space-4) var(--space-3) 0;
	}
	.lead {
		flex: none;
		display: flex;
		width: calc(var(--tap) + var(--space-2));
	}
	li:has(:global(input:checked)) {
		background: var(--tint);
	}
	li:has(:global(input:checked)) :global(.pill.value) {
		background: var(--surface);
	}
	a:active {
		background: var(--tint);
	}
	a:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	.amount {
		font-size: var(--number-row);
	}
	.currency {
		font-family: var(--font);
		font-size: 0.875rem;
		font-weight: 600;
		letter-spacing: 0;
		color: var(--text-secondary);
	}
	.small {
		font-size: 0.875rem;
		color: var(--text-secondary);
		font-variant-numeric: tabular-nums;
	}
</style>
