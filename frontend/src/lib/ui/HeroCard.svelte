<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Stat {
		label: string;
		value: string;
		unit?: string;
		/** Read instead of a value that says nothing aloud, e.g. a dash. */
		spoken?: string;
	}

	interface Props {
		icon: IconName;
		title: string;
		/** At the end of the title line, e.g. the date. */
		meta?: string;
		value: string;
		unit: string;
		/** Up to three small numbers below. */
		stats?: Stat[];
		/** Makes the card a link to its details. The caller passes a resolved address. */
		href?: string;
	}

	let { icon, title, meta, value, unit, stats = [], href }: Props = $props();
</script>

{#snippet content()}
	<span class="top">
		<span class="title"><Icon name={icon} size={18} weight={2.3} />{title}</span>
		<span class="meta">
			{meta}
			{#if href !== undefined}<Icon name="right" size={16} weight={2.3} />{/if}
		</span>
	</span>
	<span class="main">
		<span class={['number', 'value', value.length > 7 && 'long']}>{value}</span>
		<span class="unit">{unit}</span>
	</span>
	{#if stats.length > 0}
		<span class="stats">
			{#each stats as stat (stat.label)}
				<span class="stat">
					<span class="stat-label">{stat.label}</span>
					<span class="number stat-value">
						{#if stat.spoken}
							<span aria-hidden="true">{stat.value}</span>
							<span class="visually-hidden">{stat.spoken}</span>
						{:else}
							{stat.value}
						{/if}
						{#if stat.unit}<span class="stat-unit">{stat.unit}</span>{/if}
					</span>
				</span>
			{/each}
		</span>
	{/if}
{/snippet}

{#if href !== undefined}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
	<a class="hero box" {href}>{@render content()}</a>
{:else}
	<div class="hero box">{@render content()}</div>
{/if}

<style>
	.box {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-4) 1.125rem;
		text-decoration: none;
	}
	.box:focus-visible {
		outline-color: var(--accent-text);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
		font-size: var(--text-callout);
	}
	.title {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		font-weight: 700;
	}
	/* White, not the secondary colour: the sheen makes this corner lighter. */
	.meta {
		display: flex;
		align-items: center;
		gap: 2px;
		font-weight: 600;
	}
	.main {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 var(--space-2);
	}
	.value {
		font-size: var(--number-hero);
		line-height: 1.05;
		letter-spacing: -0.03em;
	}
	/* "12'345.60": smaller instead of wider than the card. */
	.long {
		font-size: calc(var(--number-hero) * 0.72);
	}
	.unit {
		font-size: var(--text-heading);
		font-weight: 700;
		color: var(--on-hero-secondary);
	}
	.stats {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 4.75rem), 1fr));
		gap: var(--space-2);
		margin-top: var(--space-1);
	}
	.stat {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.stat + .stat {
		padding-inline-start: var(--space-2);
		border-inline-start: 1px solid var(--hero-divider);
	}
	.stat-label {
		font-size: var(--text-caption);
		font-weight: 600;
		color: var(--on-hero-secondary);
	}
	.stat-value {
		font-size: var(--text-body);
		font-weight: 700;
		letter-spacing: -0.01em;
	}
	.stat-unit {
		font-family: var(--font);
		font-size: var(--text-tab);
		font-weight: 600;
		letter-spacing: 0;
		color: var(--on-hero-secondary);
	}
</style>
