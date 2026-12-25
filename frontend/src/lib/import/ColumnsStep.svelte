<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import {
		Button,
		Cell,
		desktop,
		Icon,
		ListGroup,
		Notice,
		SegmentedControl,
		SelectField,
		StatusPill,
		TextField
	} from '#lib/ui/index.ts';
	import { currencyCode } from './currencies.ts';
	import {
		columnGroups,
		currencyFor,
		exampleRows,
		hasFullTank,
		hasTime,
		missingNeeds,
		setAnswers,
		setColumn,
		setFullTank,
		setHeaderRow,
		type Flow
	} from './flow.ts';
	import type { Need } from './fields.ts';
	import { columnOf, reviewColumns, type ColumnMatch, type ColumnUse } from './match.ts';
	import type { Column } from './structure.ts';
	import { cellText, columnHint, needName, sheetName, useName, useOptions } from './texts.ts';

	/** Step 3: which column is which field. On the desktop it is the table itself, with a choice in the head of every column. */
	interface Props {
		flow: Flow;
		/** The person wanted to go on although something is missing. */
		tried: boolean;
		onchange: (flow: Flow) => void;
	}

	let { flow, tried, onchange }: Props = $props();

	const id = $props.id();
	const groups = $derived(columnGroups(flow));
	let chosen = $state('');
	const group = $derived(groups.find(([first]) => String(first.key) === chosen) ?? groups[0]);
	const sheet = $derived(group[0]);
	const tabs = $derived(
		groups.map((sheets) => ({
			value: String(sheets[0].key),
			label: sheets.map(sheetName).join(', ')
		}))
	);

	const needs: Need[] = ['date', 'volume', 'price', 'odometer'];
	const missing = $derived(reviewColumns(sheet.sheet, sheet.match).missing);

	interface Shown {
		column: Column;
		match: ColumnMatch;
		name: string;
	}
	const columns = $derived(
		sheet.sheet.columns.flatMap((column): Shown[] => {
			const match = sheet.match.columns.find(({ index }) => index === column.index);
			const name = column.header || m.import_column_unnamed({ letter: letter(column.index) });
			return match ? [{ column, match, name }] : [];
		})
	);
	const unsure = $derived(columns.filter(({ match }) => !match.certain));
	/** Those that were unsure when the step opened stand first, and stay there while they are answered. */
	let first = $state.raw<{ key: number; indices: number[] }>({ key: -1, indices: [] });
	$effect.pre(() => {
		if (first.key !== sheet.key) {
			first = { key: sheet.key, indices: unsure.map(({ column }) => column.index) };
		}
	});
	const toCheck = $derived(columns.filter(({ column }) => first.indices.includes(column.index)));
	const known = $derived(columns.filter(({ column }) => !first.indices.includes(column.index)));

	const options = useOptions();
	const use = (column: Column, value: string) =>
		onchange(setColumn(flow, sheet.key, column.index, value as ColumnUse));

	/** A to Z, AA: as spreadsheet programs name the columns. */
	function letter(index: number): string {
		const last = String.fromCharCode(65 + (index % 26));
		return index < 26 ? last : letter(Math.floor(index / 26) - 1) + last;
	}

	const rows = $derived(desktop.current ? exampleRows(sheet) : []);
	const leftText = (left: string): string =>
		left === 'start'
			? m.import_row_start()
			: left === 'total'
				? m.import_row_total()
				: left === 'header'
					? m.import_row_header()
					: m.import_row_text();

	const HEADERS = 15;
	const headerRows = $derived([
		...sheet.sheet.rows.slice(0, HEADERS).flatMap((cells, row) => {
			const words = cells.map(cellText).filter(Boolean).slice(0, 3).join(', ');
			return words === ''
				? []
				: [{ value: String(row), label: m.import_header_row({ row: String(row + 1), words }) }];
		}),
		{ value: 'none', label: m.import_header_none() }
	]);

	let currency = $derived(sheet.answers.currency ?? currencyFor(sheet));
	const currencyError = $derived(
		currencyCode(currency) === null ? m.field_currency_unknown() : undefined
	);
	function typeCurrency(value: string) {
		currency = value;
		const code = currencyCode(value);
		if (code) onchange(setAnswers(flow, sheet.key, { currency: code }));
	}
</script>

{#snippet choice({ column, match, name }: Shown)}
	<!-- Named by the column: the field alone says nothing in a list of selects. -->
	<span class="box">
		<select
			class={{ off: match.use === 'off' || match.use === 'calculated', unsure: !match.certain }}
			aria-label={m.import_column_choice({ column: name })}
			aria-describedby={match.certain ? undefined : `${id}-why-${column.index}`}
			value={match.use}
			onchange={(event) => use(column, event.currentTarget.value)}
		>
			{#each options as option (option.value)}
				<option value={option.value}>{option.label}</option>
			{/each}
		</select>
		<span class="chevron"><Icon name="down" size={18} weight={2.4} /></span>
	</span>
{/snippet}

{#snippet card(shown: Shown)}
	{const { column, match, name } = $derived(shown)}
	{const hint = $derived(columnHint(column.header, match))}
	<li>
		<div class="about">
			<div class="top">
				<strong>{name}</strong>
				{#if !match.certain}
					<StatusPill kind="attention">{m.import_check_please()}</StatusPill>
				{/if}
			</div>
			<div class="samples">
				{#each column.samples as sample, i (i)}<span>{cellText(sample)}</span>{/each}
			</div>
			{#if hint}<p id="{id}-why-{column.index}">{hint}</p>{/if}
		</div>
		{@render choice(shown)}
		{#if !match.certain}
			<Button
				variant="plain"
				aria-label={m.import_column_right_of({ column: name })}
				onclick={() => use(column, match.use)}
			>
				{m.import_column_right()}
			</Button>
		{/if}
	</li>
{/snippet}

{#if groups.length > 1 && groups.length <= 3}
	<SegmentedControl
		label={m.import_sheet_choice()}
		options={tabs}
		bind:value={() => String(sheet.key), (value) => (chosen = value)}
	/>
{:else if groups.length > 3}
	<SelectField
		label={m.import_sheet_choice()}
		options={tabs}
		bind:value={() => String(sheet.key), (value) => (chosen = value)}
	/>
{/if}
{#if group.length > 1}<p class="same">{m.import_same_columns()}</p>{/if}

<div class="needs">
	<span>{m.import_needed()}</span>
	<ul>
		{#each needs as need (need)}
			<li>
				{#if missing.includes(need)}
					<StatusPill kind="attention">
						{m.import_need_missing({ field: needName[need]() })}
					</StatusPill>
				{:else}
					<StatusPill kind="value">✓ {needName[need]()}</StatusPill>
				{/if}
			</li>
		{/each}
	</ul>
</div>
{#if tried && missingNeeds(sheet).length > 0}
	<Notice>
		{m.import_need_error({
			fields: missingNeeds(sheet)
				.map((need) => needName[need]())
				.join(', ')
		})}
	</Notice>
{:else if missing.includes('odometer')}
	<Notice tone="info">{m.import_no_odometer()}</Notice>
{/if}
{#if unsure.length > 0}
	<Notice tone="info">
		{unsure.length === 1
			? m.import_unsure_one({ total: String(columns.length) })
			: m.import_unsure({ count: String(unsure.length), total: String(columns.length) })}
	</Notice>
{/if}

{#if desktop.current}
	<!-- It scrolls sideways: the keyboard moves it through the choices in its head. -->
	<div class="card table" role="region" aria-label={m.import_table({ sheet: sheetName(sheet) })}>
		<table>
			<thead>
				<tr>
					<th scope="col"><span class="visually-hidden">{m.import_row()}</span></th>
					{#each columns as shown (shown.column.index)}
						<th scope="col">
							<strong>{shown.name}</strong>
							<small>{letter(shown.column.index)}</small>
							{@render choice(shown)}
						</th>
					{/each}
				</tr>
			</thead>
			<tbody>
				{#each rows as { row, left } (row)}
					<tr class={{ left }}>
						<th scope="row">{row + 1}</th>
						{#each columns as { column, match } (column.index)}
							<td class={{ unused: match.use === 'off' || match.use === 'calculated' }}>
								{cellText(sheet.sheet.rows[row][column.index])}
							</td>
						{/each}
					</tr>
					{#if left}
						<tr class="reason">
							<td></td>
							<td colspan={columns.length}><span>↑ {leftText(left)}</span></td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
	{#if unsure.length > 0}
		<ul class="card list">
			{#each unsure as { column, match, name } (column.index)}
				<li class="reasoned">
					<p id="{id}-why-{column.index}">
						<strong>{m.import_column_reason({ column: name, use: useName(match.use) })}</strong>
						{columnHint(column.header, match)}
					</p>
					<Button
						variant="tinted"
						aria-label={m.import_column_right_of({ column: name })}
						onclick={() => use(column, match.use)}
					>
						{m.import_column_right()}
					</Button>
				</li>
			{/each}
		</ul>
	{/if}
{:else}
	{#if toCheck.length > 0}
		<h2>{m.import_columns_check()}</h2>
		<ul class="card list">
			{#each toCheck as shown (shown.column.index)}{@render card(shown)}{/each}
		</ul>
	{/if}
	{#if known.length > 0}
		<h2>{m.import_columns_known()}</h2>
		<ul class="card list">
			{#each known as shown (shown.column.index)}{@render card(shown)}{/each}
		</ul>
	{/if}
{/if}

<ListGroup header={m.import_for_sheet()}>
	{#if !hasFullTank(sheet)}
		<Cell>
			<SelectField
				label={m.import_field_full()}
				hint={m.import_full_hint()}
				placeholder={m.import_full_later()}
				options={[
					{ value: 'always', label: m.import_full_always() },
					{ value: 'mostly', label: m.import_full_mostly() }
				]}
				bind:value={
					() => sheet.fullTank ?? '',
					(value) =>
						onchange(setFullTank(flow, sheet.key, value === 'mostly' ? 'mostly' : 'always'))
				}
			/>
		</Cell>
	{/if}
	{#if !hasTime(sheet)}
		<Cell>
			<TextField
				type="time"
				label={m.import_field_time()}
				hint={m.import_time_hint()}
				bind:value={
					() => sheet.answers.time ?? '12:00',
					(time) => onchange(setAnswers(flow, sheet.key, { time: time || undefined }))
				}
			/>
		</Cell>
	{/if}
	{#if columnOf(sheet.match, 'currency') === null}
		<Cell>
			<CurrencyField
				label={m.import_amounts_currency()}
				hint={m.import_amounts_currency_hint()}
				error={currencyError}
				bind:value={() => currency, typeCurrency}
			/>
		</Cell>
	{/if}
	<Cell>
		<SelectField
			label={m.import_header()}
			hint={m.import_header_hint()}
			options={headerRows}
			bind:value={
				() => String(sheet.sheet.headerRow ?? 'none'),
				(row) => onchange(setHeaderRow(flow, sheet.key, row === 'none' ? null : Number(row)))
			}
		/>
	</Cell>
</ListGroup>

<style>
	.same,
	.needs > span,
	.about p,
	small {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.needs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
		margin-block: var(--space-3);
	}
	.needs ul {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	h2 {
		margin: var(--space-4) var(--space-1) var(--space-2);
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--text-secondary);
	}
	.list {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.list > li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
		padding: var(--space-3) var(--space-4);
	}
	.list > li + li {
		border-top: 1px solid var(--separator);
	}
	.about {
		flex: 1 1 9rem;
		min-width: 0;
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-2);
	}
	strong {
		overflow-wrap: anywhere;
	}
	.samples {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1);
		margin-top: var(--space-1);
		font-size: var(--text-footnote);
		font-variant-numeric: tabular-nums;
	}
	.samples span {
		max-width: 100%;
		padding: 0.125rem 0.5rem;
		border-radius: 0.375rem;
		background: var(--field-bg);
		overflow-wrap: anywhere;
	}
	/* As in SelectField. */
	.box {
		position: relative;
		display: flex;
		flex: 1 1 10rem;
		min-width: 0;
	}
	.chevron {
		position: absolute;
		inset-block: 0;
		inset-inline-end: var(--space-3);
		display: flex;
		align-items: center;
		color: var(--accent-text);
		pointer-events: none;
	}
	select {
		appearance: none;
		flex: 1;
		width: 100%;
		min-width: 0;
		min-height: var(--tap);
		padding: 0 2.5rem 0 var(--space-3);
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font: inherit;
		font-size: var(--input-size);
		text-overflow: ellipsis;
	}
	select:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
	select.unsure {
		border: 2px solid var(--warning-text);
	}
	select.off {
		color: var(--text-secondary);
	}
	.reasoned p {
		flex: 1 1 20rem;
	}
	.table {
		overflow-x: auto;
		padding: var(--space-3);
	}
	table {
		border-collapse: collapse;
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		padding: 0.375rem 0.5rem;
		text-align: start;
		vertical-align: top;
		white-space: nowrap;
	}
	td {
		max-width: 14rem;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	thead strong {
		display: inline-block;
		max-width: 12rem;
		overflow: hidden;
		text-overflow: ellipsis;
		vertical-align: bottom;
	}
	thead .box {
		width: 10.5rem;
		margin-top: var(--space-1);
	}
	tbody tr:not(.reason) > * {
		border-top: 1px solid var(--separator);
	}
	tbody th {
		font-weight: 400;
		color: var(--text-secondary);
	}
	.unused,
	.left td,
	.reason td {
		color: var(--text-secondary);
	}
	.reason td {
		padding-top: 0;
		font-size: var(--text-footnote);
	}
</style>
