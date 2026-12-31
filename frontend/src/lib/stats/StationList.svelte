<script lang="ts">
	import { tick } from 'svelte';
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import type { StationRow } from './stations.ts';
	import { FIRST_ROWS, isLong } from './view.ts';

	/** The stations in the order of the server: the first ones, and all of them when asked for. */
	let { rows }: { rows: StationRow[] } = $props();

	const id = $props.id();
	let all = $state(false);
	let list: HTMLElement;
	const short = $derived(!all && isLong(rows.length));
	const shown = $derived(short ? rows.slice(0, FIRST_ROWS) : rows);

	async function showAll() {
		all = true;
		// The button is gone: the focus goes to the first new row, not nowhere.
		await tick();
		list.children[FIRST_ROWS]?.querySelector('a')?.focus({ preventScroll: true });
	}
</script>

<h2 id="{id}-title">{m.stat_stations_list()}</h2>
<!-- The role: without markers Safari takes it for no list. -->
<ol bind:this={list} role="list" aria-labelledby="{id}-title">
	<!-- Two stations may have the same name. -->
	{#each shown as { query, name, visits, sums, price }, index (index)}
		<li>
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved here -->
			<a href={resolve('/history') + query}>
				<span class="texts">
					<span class="side">
						<strong>{name}</strong>
						{#if price}<span class="small">{price}</span>{/if}
					</span>
					<span class="side end">
						<span class="visits">{visits}</span>
						<span class="small">{sums}</span>
					</span>
				</span><span class="chevron"><Icon name="right" size={16} weight={2.4} /></span>
			</a>
		</li>
	{/each}
</ol>
{#if short}
	<button type="button" onclick={showAll}>
		{m.stat_stations_all({ count: String(rows.length) })}
	</button>
{/if}

<style>
	h2 {
		margin: 0;
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	ol {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	a {
		display: grid;
		grid-template-columns: 1fr auto;
		align-items: center;
		gap: 0 var(--space-3);
		padding-block: var(--space-2);
		color: var(--text);
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	a:active {
		background: var(--tint);
	}
	.texts {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-3);
		min-width: 0;
	}
	.chevron {
		display: flex;
		color: var(--text-secondary);
	}
	li + li {
		border-top: 0.5px solid var(--separator);
	}
	.side {
		display: flex;
		flex: 1 1 9rem;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.end {
		flex: 0 1 auto;
		margin-inline-start: auto;
		text-align: end;
	}
	strong,
	.visits {
		font-size: var(--text-callout);
		font-weight: 600;
	}
	.small {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.end {
		font-variant-numeric: tabular-nums;
	}
	button {
		width: 100%;
		min-height: var(--tap);
		padding: 0;
		border: 0;
		border-top: 0.5px solid var(--separator);
		background: transparent;
		color: var(--accent-text);
		font-weight: 600;
		text-align: start;
		cursor: pointer;
	}
	button:active {
		opacity: 0.7;
	}
</style>
