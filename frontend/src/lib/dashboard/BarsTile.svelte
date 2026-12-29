<script lang="ts">
	import { Icon, type IconName } from '#lib/ui/index.ts';

	/**
	 * A wide tile: the number, and the amounts of the last months as small bars below it. The bars are a picture; the page behind the tile
	 * has the same numbers as a table, and the description is read after the tile.
	 */
	interface Props {
		icon: IconName;
		label: string;
		value: string;
		unit?: string;
		note?: string;
		spoken?: string;
		/** Oldest first; the newest month is at the right. */
		months: { amount: number; running: boolean }[];
		description: string;
		/** The caller passes a resolved address. */
		href?: string;
	}

	let { icon, label, value, unit, note, spoken, months, description, href }: Props = $props();
	const id = $props.id();
	const SLOTS = 12;
	const most = $derived(Math.max(...months.map(({ amount }) => amount), 0));
	/** A month without payments is a flat line, not nothing. */
	const height = (amount: number) => (most > 0 ? Math.max(4, (amount / most) * 100) : 4);
</script>

{#snippet content()}
	<span class="label">
		<Icon name={icon} size={16} />
		<span id="{id}-label">{label}</span>
		{#if href !== undefined}
			<span class="chevron"><Icon name="right" size={12} weight={2.8} /></span>
		{/if}
	</span>
	<span class="main">
		{#if spoken}
			<span class="number" aria-hidden="true">{value}</span>
			<span class="visually-hidden">{spoken}</span>
		{:else}
			<span class="number">{value}</span>
		{/if}
		{#if unit}<span class="unit">{unit}</span>{/if}
		{#if note}<span class="note">{note}</span>{/if}
	</span>
	<span class="bars" aria-hidden="true">
		{#each { length: Math.max(0, SLOTS - months.length) }, empty (empty)}<i class="empty"
			></i>{/each}
		{#each months as { amount, running }, index (index)}
			<i class={{ running }} style:height="{height(amount)}%"></i>
		{/each}
	</span>
	{#if description}<span class="visually-hidden" id="{id}-description">{description}</span>{/if}
{/snippet}

{#if href !== undefined}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class="card tile" {href} aria-describedby={description ? `${id}-description` : undefined}>
		{@render content()}
	</a>
{:else}
	<div class="card tile" role="group" aria-labelledby="{id}-label">{@render content()}</div>
{/if}

<style>
	.tile {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		min-width: 0;
		padding: 0.875rem var(--space-4);
	}
	a {
		color: inherit;
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	.chevron {
		position: absolute;
		inset-block-start: 1.1rem;
		inset-inline-end: 0.5625rem;
		display: flex;
		color: var(--accent-text);
	}
	.label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		font-size: var(--text-footnote);
		font-weight: 600;
		color: var(--accent-text);
	}
	.main {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 0.3125rem;
	}
	.number {
		font-size: var(--number-tile);
	}
	.unit {
		font-size: var(--text-callout);
		font-weight: 500;
		color: var(--text-secondary);
	}
	.note {
		flex-basis: 100%;
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.bars {
		display: flex;
		align-items: flex-end;
		gap: 3px;
		height: 2.75rem;
	}
	i {
		flex: 1;
		min-width: 0;
		border-radius: 2px 2px 0 0;
		background: var(--accent);
	}
	i.running {
		opacity: 0.55;
	}
	i.empty {
		height: 0;
	}
</style>
