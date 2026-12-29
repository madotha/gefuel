<script lang="ts">
	import { tick } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';
	import type { StatTable } from './view.ts';

	/** The numbers of a chart as a table: the first rows, and all of them when asked for. */
	let { table }: { table: StatTable } = $props();

	/** A list a little longer than this is shown whole: a button for two rows is no help. */
	const FIRST = 12;
	const SLACK = 3;

	let all = $state(false);
	let body: HTMLElement;
	let room = $state(0);
	let needed = $state(0);
	/** With very large text: then it moves sideways inside its card, also by keyboard. */
	const wide = $derived(needed > room);
	const short = $derived(!all && table.rows.length > FIRST + SLACK);
	const rows = $derived(short ? table.rows.slice(0, FIRST) : table.rows);

	async function showAll() {
		all = true;
		// The button is gone: the focus goes to the first new row, not nowhere.
		await tick();
		(body.children[FIRST] as HTMLElement | undefined)?.focus({ preventScroll: true });
	}
</script>

<!-- A stop for the keyboard only while it can be scrolled: not every browser gives one by itself. Then it is a named region, which the
     check cannot see. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
	class="room"
	role={wide ? 'region' : undefined}
	aria-label={wide ? table.caption : undefined}
	tabindex={wide ? 0 : undefined}
	bind:clientWidth={room}
>
	<table bind:offsetWidth={needed}>
		<caption class="visually-hidden">{table.caption}</caption>
		<thead>
			<tr>
				{#each table.columns as column (column)}<th scope="col">{column}</th>{/each}
			</tr>
		</thead>
		<tbody bind:this={body}>
			{#each rows as { key, cells } (key)}
				<tr tabindex="-1">
					{#each cells as cell, index (index)}
						{#if index === 0}<th scope="row">{cell}</th>
						{:else if cell === '–'}
							<td>
								<span aria-hidden="true">–</span><span class="visually-hidden">
									{m.home_no_value()}
								</span>
							</td>
						{:else}<td>{cell}</td>{/if}
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>
{#if short}
	<button type="button" onclick={showAll}>
		{m.stat_table_all({ count: String(table.rows.length) })}
	</button>
{/if}

<style>
	.room {
		overflow-x: auto;
	}
	.room:focus-visible {
		outline-offset: -3px;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		padding: var(--space-2) var(--space-1);
		text-align: end;
	}
	th:first-child {
		padding-inline-start: var(--space-4);
		text-align: start;
	}
	th:last-child,
	td:last-child {
		padding-inline-end: var(--space-4);
	}
	thead th {
		color: var(--text-secondary);
		font-size: var(--text-caption);
		font-weight: 600;
		vertical-align: bottom;
	}
	tbody th {
		font-weight: 500;
	}
	tbody tr {
		border-top: 0.5px solid var(--separator);
	}
	button {
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-4);
		border: 0;
		border-top: 0.5px solid var(--separator);
		border-radius: 0 0 var(--radius) var(--radius);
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
