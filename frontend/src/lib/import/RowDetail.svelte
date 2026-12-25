<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { m } from '#lib/paraglide/messages.js';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import { editableNumber } from '#lib/number.ts';
	import { Button, Notice, SelectField, TextField } from '#lib/ui/index.ts';
	import { currencyCode } from './currencies.ts';
	import type { Doubt } from './doubt.ts';
	import {
		answerItems,
		changeRows,
		editableFields,
		resetRow,
		rowsOf,
		type Flow,
		type SheetFlow
	} from './flow.ts';
	import { catalogues, type FieldKey } from './fields.ts';
	import { columnOf } from './match.ts';
	import { ownValue } from './own.ts';
	import type { ImportRow } from './rows.ts';
	import type { Cell } from './table.ts';
	import {
		decisionText,
		doubtText,
		doubtTitle,
		rowDate,
		rowNumber,
		rowPaid,
		sheetTitle,
		useName
	} from './texts.ts';

	/** One row between its neighbours, and everything that can be said about it. */
	interface Props {
		flow: Flow;
		sheet: SheetFlow;
		row: ImportRow;
		where: string;
		onchange: (flow: Flow) => void;
		/** Left out: no other row waits. */
		onnext?: () => void;
	}

	let { flow, sheet, row, where, onchange, onnext }: Props = $props();

	const rows = $derived(rowsOf(sheet).rows);
	const at = $derived(rows.findIndex((each) => each.row === row.row));
	const around = $derived(rows.slice(Math.max(0, at - 1), at + 2));
	const doubts = $derived(row.skipped === null ? row.doubts.filter(({ settled }) => !settled) : []);
	const change = $derived(sheet.changes.get(row.row));
	const withTrip = $derived(around.some(({ values }) => values.trip_a_km !== ''));

	let heading: HTMLElement;

	async function answer(next: Flow) {
		onchange(next);
		await tick();
		if (document.activeElement === document.body) heading?.focus({ preventScroll: true });
	}

	// ---- Another value ----

	/** What the fields hold as the form shows them: only what is typed differently is a change. */
	function shown(key: FieldKey): string {
		const typed = change?.values?.[key];
		if (typed !== undefined) return typed;
		if (sheet.sheet.own) return ownValue(sheet.sheet.rows[row.row], key);
		const index = columnOf(sheet.match, key);
		const cell: Cell = index === null ? null : (sheet.sheet.rows[row.row][index] ?? null);
		if (key === 'date') return row.values.occurred_at.slice(0, 10);
		if (cell?.kind === 'number') return editableNumber(cell.value);
		return cell?.kind === 'text' ? cell.text : '';
	}
	/** The fields stay while the page is open, also when their question is answered. */
	const fields = untrack(() => editableFields(sheet, doubts));
	const held = () => Object.fromEntries(fields.map((key) => [key, shown(key)]));
	let start = $state.raw<Record<string, string>>(untrack(held));
	let texts = $state<Record<string, string>>(untrack(held));
	const typed = $derived(fields.filter((key) => texts[key] !== start[key]));

	const { fields: catalogue } = catalogues.fuel_stop;
	const isNumber = (key: FieldKey) => ['distance', 'number'].includes(catalogue[key].type);
	const yesNo = [
		{ value: 'yes', label: m.value_yes() },
		{ value: 'no', label: m.value_no() }
	];

	function apply(event: SubmitEvent) {
		event.preventDefault();
		if (typed.length === 0) return;
		const values = Object.fromEntries(typed.map((key) => [key, texts[key]]));
		start = { ...texts };
		void answer(changeRows(flow, [{ sheet, row }], { values }));
	}

	async function takeBack() {
		await answer(resetRow(flow, { sheet, row }));
		start = held();
		texts = held();
	}

	// ---- Another currency ----

	const abroad = $derived(doubts.find(({ code }) => code === 'other_currency'));
	let currency = $state(untrack(() => abroad?.values.currency ?? ''));
	let price = $state(untrack(() => abroad?.values.price_per_l ?? ''));
	let currencyError = $state('');
	let priceError = $state('');

	function convert(event: SubmitEvent) {
		event.preventDefault();
		const code = currencyCode(currency);
		currencyError = code === null ? m.field_currency_unknown() : '';
		priceError = price.trim() === '' ? m.import_price_needed() : '';
		if (code === null || priceError) return;
		void answer(
			changeRows(flow, [{ sheet, row }], { foreign: { currency: code, price_per_l: price } })
		);
	}

	const offers = (doubt: Doubt, action: 'accept' | 'missed_previous' | 'keep_currency') =>
		doubt.actions.includes(action);
	const say = (doubt: Doubt, action: 'accept' | 'missed_previous' | 'keep_currency') =>
		void answer(answerItems(flow, [{ sheet, row, doubt }], action));
</script>

<section class="card" aria-label={where}>
	<h2 bind:this={heading} tabindex="-1">{where}</h2>
	<p class="sub">{[sheetTitle(sheet), rowDate(row)].filter(Boolean).join(' · ')}</p>

	<div class="around">
		<table>
			<thead>
				<tr>
					<th scope="col">{m.import_row()}</th>
					<th scope="col">{m.import_short_odometer()}</th>
					{#if withTrip}<th scope="col">{m.stop_trip_a()}</th>{/if}
					<th scope="col">{m.import_field_volume()}</th>
					<th scope="col">{m.import_field_paid()}</th>
				</tr>
			</thead>
			<tbody>
				{#each around as each (each.row)}
					<tr class={{ this: each.row === row.row }}>
						<th scope="row">{each.row + 1} · {rowDate(each)}</th>
						<td>{rowNumber(each.values.odometer_km)}</td>
						{#if withTrip}<td>{rowNumber(each.values.trip_a_km)}</td>{/if}
						<td>{rowNumber(each.values.volume_l)}</td>
						<td>{rowPaid(each)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>

	{#each doubts as doubt, i (i)}
		<div class={['doubt', doubt.severity]}>
			<h3>{doubtTitle(doubt)}</h3>
			<p>{doubtText(doubt, row)}</p>
			<div class="buttons">
				{#if offers(doubt, 'missed_previous')}
					<Button variant="tinted" onclick={() => say(doubt, 'missed_previous')}>
						{m.stop_missed()}
					</Button>
				{/if}
				{#if offers(doubt, 'keep_currency')}
					<Button variant="tinted" onclick={() => say(doubt, 'keep_currency')}>
						{m.import_action_keep_currency()}
					</Button>
				{/if}
				{#if offers(doubt, 'accept')}
					<Button variant="tinted" onclick={() => say(doubt, 'accept')}>
						{m.import_action_accept()}
					</Button>
				{/if}
			</div>
			{#if doubt.code === 'other_currency'}
				<form onsubmit={convert} novalidate>
					<CurrencyField label={m.import_paid_in()} bind:value={currency} error={currencyError} />
					<TextField
						label={m.import_price_there()}
						hint={m.import_price_there_hint()}
						inputmode="decimal"
						autocomplete="off"
						error={priceError || undefined}
						bind:value={price}
					/>
					<Button type="submit" variant="tinted">{m.import_action_currency_use()}</Button>
				</form>
			{/if}
		</div>
	{/each}

	{#if change}
		<div class="said">
			<Notice tone="info">{m.import_said({ answer: decisionText(change) })}</Notice>
			<Button variant="plain" onclick={takeBack}>
				{m.import_take_back()}
			</Button>
		</div>
	{/if}

	{#if row.skipped === null}
		{#if fields.length > 0}
			<form onsubmit={apply} novalidate>
				<h3>{m.import_action_change()}</h3>
				{#each fields as key (key)}
					{#if catalogue[key].type === 'boolean'}
						<SelectField
							label={useName(key)}
							options={yesNo}
							placeholder={m.choose_placeholder()}
							bind:value={texts[key]}
						/>
					{:else}
						<TextField
							label={useName(key)}
							type={key === 'date' ? 'date' : 'text'}
							inputmode={isNumber(key) ? 'decimal' : undefined}
							autocomplete="off"
							bind:value={texts[key]}
						/>
					{/if}
				{/each}
				<Button type="submit" variant="tinted" disabled={typed.length === 0}>
					{m.import_apply()}
				</Button>
			</form>
		{/if}
		<Button
			variant="plain"
			onclick={() => void answer(changeRows(flow, [{ sheet, row }], { skip: true }))}
		>
			{m.import_action_skip()}
		</Button>
	{/if}
	{#if onnext}
		<div class="next">
			<Button variant={doubts.length > 0 ? 'outline' : 'filled'} onclick={onnext}>
				{m.import_next_row()}
			</Button>
		</div>
	{/if}
</section>

<style>
	section {
		padding: var(--space-4);
	}
	h2 {
		font-size: var(--text-heading);
	}
	h3 {
		margin: 0;
		font-size: var(--text-body);
		font-weight: 700;
	}
	.sub,
	.doubt p {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.doubt p {
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.around {
		margin-block: var(--space-3);
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--text-footnote);
		font-variant-numeric: tabular-nums;
	}
	th,
	td {
		padding: 0.375rem 0.25rem;
		text-align: end;
		font-weight: 400;
		overflow-wrap: normal;
	}
	thead th {
		color: var(--text-secondary);
	}
	tr > :first-child {
		text-align: start;
	}
	tbody tr > * {
		border-top: 1px solid var(--separator);
	}
	.this > * {
		background: var(--tint);
		font-weight: 700;
	}
	.doubt {
		margin-top: var(--space-3);
		padding: var(--space-3);
		border-radius: var(--radius-field);
		background: var(--warning-bg);
		color: var(--warning-text);
	}
	.doubt p {
		margin: 0;
		color: inherit;
	}
	.doubt.must {
		background: transparent;
		color: var(--text);
		box-shadow: inset 0 0 0 2px var(--danger);
	}
	.buttons,
	.next {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		margin-top: var(--space-2);
	}
	.doubt form {
		padding: var(--space-3);
		border-radius: var(--radius-field);
		background: var(--surface);
		color: var(--text);
	}
	form {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: var(--space-2);
		margin-top: var(--space-3);
	}
	.said {
		margin-top: var(--space-3);
	}
	.next > :global(button) {
		flex: 1;
	}
</style>
