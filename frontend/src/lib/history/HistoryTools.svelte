<script lang="ts">
	import { onDestroy } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Icon, SegmentedControl } from '#lib/ui/index.ts';
	import { nouns } from './entry.ts';
	import { yearChoices } from './filter.ts';
	import { stopHistory } from './history.svelte.ts';
	import { chooseFilter } from './open.ts';

	/** On the desktop at the end of the title's line: the search, the year, and the file of what they leave. */
	interface Props {
		oncsv: () => void;
		/** Not there with a server that keeps no choice of columns. */
		oncolumns?: () => void;
	}

	let { oncsv, oncolumns }: Props = $props();

	/** So the server is not asked at every key. */
	const WAIT_MS = 250;
	/** More years than this are a list to choose from. */
	const SEGMENTS = 3;

	let timer: ReturnType<typeof setTimeout> | undefined;
	/** What is typed and not asked for yet. */
	let typing = $state<string | null>(null);
	let input: HTMLInputElement;
	const words = $derived(nouns(stopHistory.mixed));
	const text = $derived(typing ?? stopHistory.filter.text);
	const years = $derived(yearChoices(stopHistory.years, stopHistory.filter.year));
	const options = $derived([
		...years.map((year) => ({ value: String(year), label: String(year) })),
		{ value: '', label: m.history_all_years() }
	]);
	const year = $derived(String(stopHistory.filter.year ?? ''));

	onDestroy(() => clearTimeout(timer));

	function search() {
		clearTimeout(timer);
		if (typing === null) return;
		chooseFilter({ ...stopHistory.filter, text: typing });
		typing = null;
	}

	function typed(value: string) {
		typing = value;
		clearTimeout(timer);
		timer = setTimeout(search, WAIT_MS);
	}

	function clear() {
		typed('');
		search();
		input.focus();
	}

	function chooseYear(value: string) {
		clearTimeout(timer);
		const wanted = text;
		typing = null;
		chooseFilter({
			...stopHistory.filter,
			year: value === '' ? null : Number(value),
			text: wanted
		});
	}
</script>

<div class="tools">
	<form
		role="search"
		onsubmit={(event) => {
			event.preventDefault();
			search();
		}}
	>
		<Icon name="search" size={18} weight={2.3} />
		<input
			bind:this={input}
			type="search"
			aria-label={m.history_search(words)}
			placeholder={stopHistory.mixed ? m.history_search_hint_entries() : m.history_search_hint()}
			maxlength={100}
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			enterkeyhint="search"
			value={text}
			oninput={(event) => typed(event.currentTarget.value)}
			onkeydown={(event) => {
				// The first Escape empties the field, the next one is for the sheet.
				if (event.key !== 'Escape' || text === '') return;
				event.preventDefault();
				clear();
			}}
		/>
		{#if text !== ''}
			<button type="button" aria-label={m.history_search_clear()} onclick={clear}>
				<Icon name="close" size={16} weight={2.6} />
			</button>
		{/if}
	</form>
	{#if years.length > SEGMENTS}
		<select aria-label={m.history_year()} bind:value={() => year, chooseYear}>
			{#each [...options].reverse() as option (option.value)}
				<option value={option.value}>{option.label}</option>
			{/each}
		</select>
	{:else if years.length > 0}
		<div class="years">
			<SegmentedControl
				label={m.history_year()}
				quiet
				{options}
				bind:value={() => year, chooseYear}
			/>
		</div>
	{/if}
	<div class="table">
		{#if oncolumns}
			<Button variant="tinted" onclick={oncolumns}>
				<Icon name="columns" size={18} weight={2.4} />
				{m.columns_title()}
			</Button>
		{/if}
		<Button
			variant="tinted"
			aria-label={stopHistory.active ? m.history_csv_matching(words) : m.history_csv_all(words)}
			onclick={oncsv}
		>
			<Icon name="share" size={18} weight={2.4} />
			{m.history_csv()}
		</Button>
	</div>
</div>

<style>
	.tools {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		flex: 1;
		gap: var(--space-3);
		min-width: 0;
	}
	form {
		position: relative;
		display: flex;
		align-items: center;
		flex: 0 1 16rem;
		min-width: 0;
	}
	form > :global(svg) {
		position: absolute;
		inset-inline-start: 0.75rem;
		pointer-events: none;
	}
	input,
	select {
		min-width: 0;
		min-height: var(--tap);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font: inherit;
		font-size: var(--text-callout);
	}
	input {
		width: 100%;
		padding: 0 2.75rem 0 2.375rem;
		appearance: none;
		text-overflow: ellipsis;
	}
	/* The browser's own cross is smaller than a finger. */
	input::-webkit-search-cancel-button {
		display: none;
	}
	select {
		flex: none;
		padding: 0 var(--space-3);
	}
	input:focus-visible,
	select:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	form button {
		position: absolute;
		inset-inline-end: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-secondary);
		cursor: pointer;
	}
	.years,
	.table {
		flex: none;
	}
	.table {
		display: flex;
		gap: var(--space-2);
	}
	/* Beside an open sheet there is no room for them. */
	:global(:root:has(dialog.beside[open])) .table {
		display: none;
	}
	.years :global(label) {
		flex: 1 0 auto;
		min-width: var(--tap);
		padding-inline: var(--space-3);
	}
	.years :global(.segments) {
		flex-wrap: nowrap;
	}
</style>
