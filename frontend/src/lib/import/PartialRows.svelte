<script lang="ts">
	import { formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Disclosure, SelectField } from '#lib/ui/index.ts';
	import { changeRows, rowsOf, type Flow, type SheetFlow } from './flow.ts';
	import { rowDate, sheetName } from './texts.ts';

	/** "Mostly full": the person ticks the stops that were not, one year at a time. */
	interface Props {
		flow: Flow;
		sheet: SheetFlow;
		/** With the name of the sheet: there are several. */
		named: boolean;
		onchange: (flow: Flow) => void;
	}

	let { flow, sheet, named, onchange }: Props = $props();

	const rows = $derived(rowsOf(sheet).rows.filter(({ skipped }) => skipped === null));
	const yearOf = (row: (typeof rows)[number]) => row.values.occurred_at.slice(0, 4);
	const years = $derived(
		[...new Set(rows.map(yearOf))]
			.filter(Boolean)
			.sort()
			.reverse()
			.map((year) => ({ value: year, label: year }))
	);
	let chosen = $state('');
	const year = $derived(years.some(({ value }) => value === chosen) ? chosen : years[0]?.value);
	const partial = $derived(rows.filter(({ values }) => !values.is_full).length);
</script>

<Disclosure
	label={named ? m.import_partial_of({ sheet: sheetName(sheet) }) : m.import_partial()}
	hint={m.import_partial_hint({ count: String(partial) })}
>
	<div class="inside">
		<SelectField
			label={m.stats_year()}
			options={years}
			bind:value={() => year ?? '', (value) => (chosen = value)}
		/>
		<ul>
			{#each rows.filter((row) => yearOf(row) === year) as row (row.row)}
				<li>
					<label>
						<input
							type="checkbox"
							checked={!row.values.is_full}
							onchange={(event) =>
								onchange(
									changeRows(flow, [{ sheet, row }], {
										values: { full_tank: event.currentTarget.checked ? 'no' : 'yes' }
									})
								)}
						/>
						<span>{rowDate(row)}</span>
						<span class="litres">
							{row.values.volume_l && `${formatNumber(row.values.volume_l)} l`}
						</span>
					</label>
				</li>
			{/each}
		</ul>
	</div>
</Disclosure>

<style>
	.inside {
		padding: 0 var(--space-4) var(--space-3);
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	label {
		display: flex;
		align-items: center;
		gap: var(--space-3);
		min-height: var(--tap);
		cursor: pointer;
	}
	input {
		flex: none;
		width: 1.25rem;
		height: 1.25rem;
		accent-color: var(--accent);
	}
	.litres {
		margin-inline-start: auto;
		font-variant-numeric: tabular-nums;
	}
</style>
