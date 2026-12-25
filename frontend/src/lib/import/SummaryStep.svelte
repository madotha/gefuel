<script lang="ts">
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatLitres } from '#lib/history/stops.ts';
	import { formatDate, formatDecimals, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, desktop, Disclosure, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';
	import {
		needsLook,
		rowsOf,
		setTankFull,
		startOf,
		summaries,
		type Flow,
		type Line,
		type Summary
	} from './flow.ts';
	import { consumption, leftText, stops } from './texts.ts';

	/** Step 5: the sums to compare with the sheet, before anything is stored. */
	let { flow, onchange }: { flow: Flow; onchange: (flow: Flow) => void } = $props();

	const all = $derived(summaries(flow));
	const start = $derived(new Map(all.map(({ sheet }) => [sheet.key, startOf(sheet)])));
	/** Step 4 has said it when it was there. */
	const left = $derived(needsLook(flow) ? '' : leftText(flow));

	const km = (line: Line) => (line.km === null ? '–' : formatNumber(line.km));
	const paid = (line: Line, currency: string) =>
		formatDecimals(line.paid, currencyDecimals(currency));

	const head = ({ sheet, all: line, from, to, duplicates }: Summary): string =>
		[
			sheet.goal === 'new' ? m.import_goal_new() : m.import_existing(),
			sheet.goal === 'new' ? stops(line.stops) : m.import_new_stops({ count: String(line.stops) }),
			m.import_period({ from: formatDate(from), to: formatDate(to) }),
			...(duplicates > 0 ? [m.import_already({ count: String(duplicates) })] : [])
		].join(' · ');
</script>

{#snippet years({ years: lines, all: line, currency }: Summary)}
	<div class="years">
		<table>
			<thead>
				<tr>
					<th scope="col">{m.stats_year()}</th>
					<th scope="col">{m.import_short_stops()}</th>
					<th scope="col">{m.import_short_km()}</th>
					<th scope="col">{m.import_field_volume()}</th>
					<th scope="col">{currency}</th>
					<th scope="col">{m.import_short_consumption()}</th>
				</tr>
			</thead>
			<tbody>
				{#each [...lines, line] as each (each.year)}
					<tr class={{ all: each.year === null }}>
						<th scope="row">{each.year ?? m.import_all_years()}</th>
						<td>{each.stops}</td>
						<td>{km(each)}</td>
						<td>{formatLitres(each.litres)}</td>
						<td>{paid(each, currency)}</td>
						<td>{consumption(each.per100)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
{/snippet}

<p class="intro">{m.import_summary_intro()}</p>
{#if all.length === 0}
	<Notice tone="info">{m.import_nothing_left()}</Notice>
{/if}
<div class={{ beside: all.length > 1 }}>
	{#each all as summary (summary.sheet.key)}
		{const { sheet, currency, all: line } = $derived(summary)}
		{const bought = $derived(start.get(sheet.key))}
		<section class="card vehicle">
			<h2>{sheet.target?.name ?? sheet.vehicle.name}</h2>
			<p>{head(summary)}</p>
			<dl>
				<div>
					<dt>{m.stats_km()}</dt>
					<dd class="number">{km(line)}</dd>
				</div>
				<div>
					<dt>{m.import_field_volume()}</dt>
					<dd class="number">{formatLitres(line.litres)}</dd>
				</div>
				<div>
					<dt>{m.import_paid_currency({ currency })}</dt>
					<dd class="number">{paid(line, currency)}</dd>
				</div>
				<div>
					<dt>L/100 km</dt>
					<dd class="number">{consumption(line.per100)}</dd>
				</div>
			</dl>
			{#if desktop.current}
				{@render years(summary)}
			{:else}
				<Disclosure
					label={m.stats_years_title()}
					hint={m.import_years({ count: String(summary.years.length) })}
				>
					{@render years(summary)}
				</Disclosure>
			{/if}
			{#if bought}
				<ListGroup>
					<Cell
						label={m.import_bought()}
						hint={bought.purchase_odometer_km
							? m.import_bought_text({
									date: formatDate(bought.purchase_date),
									km: formatNumber(bought.purchase_odometer_km)
								})
							: formatDate(bought.purchase_date)}
					/>
					{#if bought.purchase_odometer_km}
						<Cell>
							<SwitchRow
								label={m.vehicle_purchase_full()}
								hint={rowsOf(sheet).start?.tankFull
									? m.import_bought_full_note({
											note: rowsOf(sheet).start?.note.slice(0, 80) ?? ''
										})
									: m.vehicle_purchase_full_hint()}
								bind:checked={
									() => bought.purchase_full_tank,
									(on) => onchange(setTankFull(flow, sheet.key, on))
								}
							/>
						</Cell>
					{/if}
				</ListGroup>
			{/if}
			{#if summary.skipped.length > 0}
				<p>
					{summary.skipped.length === 1
						? m.import_skipped_one({ row: String(summary.skipped[0] + 1) })
						: m.import_skipped({
								count: String(summary.skipped.length),
								rows: summary.skipped
									.slice(0, 10)
									.map((row) => row + 1)
									.join(', ')
							})}
				</p>
			{/if}
			{#if summary.unrated > 0}
				<p>{m.import_unrated({ count: String(summary.unrated) })}</p>
			{/if}
		</section>
	{/each}
</div>
{#if left}<Notice tone="info">{left}</Notice>{/if}
<Notice tone="info">{m.import_mean_note()}</Notice>

<style>
	.intro {
		margin-bottom: var(--space-3);
		color: var(--text-secondary);
	}
	.vehicle {
		min-width: 0;
		padding: var(--space-4);
		margin-bottom: var(--space-3);
	}
	h2 {
		font-size: var(--text-heading);
		overflow-wrap: anywhere;
	}
	p {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 7rem), 1fr));
		gap: var(--space-3);
		margin-block: var(--space-3);
	}
	dl > div {
		display: flex;
		flex-direction: column-reverse;
	}
	dt {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	dd {
		margin: 0;
		font-size: var(--text-title);
	}
	.years {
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
		padding: 0.375rem 0.1875rem;
		text-align: end;
		font-weight: 400;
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
	.all > * {
		font-weight: 700;
	}
	@media (min-width: 1280px) {
		.beside {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			align-items: start;
			gap: 0 1.25rem;
		}
	}
</style>
