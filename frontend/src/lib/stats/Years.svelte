<script lang="ts">
	import type { CostYear } from '#lib/api/client.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { formatConsumption, formatExact, formatLitres } from '#lib/history/stops.ts';
	import { formatFixed } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { desktop, StatusPill } from '#lib/ui/index.ts';

	/** The vehicle's numbers per year: cards on the phone, a table on the desktop. */
	interface Props {
		/** Newest first. */
		years: CostYear[];
		currency: string;
		/** The vehicle has other costs: total, fuel and the rest stand first. */
		split: boolean;
	}

	let { years, currency, split }: Props = $props();

	const thisYear = Number(localDate().slice(0, 4));

	/** The numbers about fuel, as they are without other costs. */
	const fuelNumbers = ({ fuel }: CostYear) => [
		{
			label: m.stats_km(),
			value: fuel?.driven_km && formatFixed(fuel.driven_km, 0),
			unit: 'km'
		},
		{
			label: m.detail_consumption(),
			value: fuel?.l_per_100km && formatConsumption(fuel.l_per_100km),
			unit: 'L/100 km'
		},
		{
			label: split ? m.home_fuel_per_100() : m.stats_cost_per_100(),
			value: fuel?.cost_per_100km && formatExact(fuel.cost_per_100km),
			unit: currency
		},
		{
			label: m.stop_litres(),
			value: fuel && formatLitres(fuel.volume_l),
			unit: m.unit_litre()
		},
		{ label: m.stats_stops(), value: fuel && String(fuel.stop_count), unit: '' }
	];
	/** With other costs. The table has room for the first ones only. */
	const allNumbers = (year: CostYear) => {
		const [km, consumption, ...rest] = fuelNumbers(year);
		return [
			{ label: m.cost_group_fuel(), value: formatExact(year.fuel_total), unit: currency },
			{ label: m.costs_rest(), value: formatExact(year.other_total), unit: currency },
			km,
			{
				label: m.costs_per_km_title(),
				value: year.cost_per_km && formatExact(year.cost_per_km),
				unit: currency
			},
			consumption,
			...(desktop.current ? [] : rest)
		];
	};

	const rows = $derived(
		years.map((year) => ({
			year: String(year.year),
			running: year.year === thisYear,
			cost: `${formatExact(year.total)} ${currency}`,
			numbers: split ? allNumbers(year) : fuelNumbers(year)
		}))
	);
	const cost = $derived(split ? m.costs_total() : m.stats_cost());
</script>

{#snippet name(row: (typeof rows)[number])}
	<span class="name">
		{row.year}
		{#if row.running}<StatusPill kind="partial">{m.stats_so_far()}</StatusPill>{/if}
	</span>
{/snippet}

{#snippet amount(value: string | null | undefined, unit: string | undefined)}
	{#if value}
		<span class="number">{value}</span>
		{#if unit}<span class="unit">{unit}</span>{/if}
	{:else}
		<span aria-hidden="true">–</span><span class="visually-hidden">{m.home_no_value()}</span>
	{/if}
{/snippet}

<section aria-labelledby="years">
	<h2 id="years">{m.stats_years_title()}</h2>
	{#if desktop.current}
		<div class="card">
			<table aria-labelledby="years">
				<thead>
					<tr>
						<th scope="col">{m.stats_year()}</th>
						{#each rows[0].numbers as { label } (label)}<th scope="col">{label}</th>{/each}
						<th scope="col">{cost}</th>
					</tr>
				</thead>
				<tbody>
					{#each rows as row (row.year)}
						<tr>
							<th scope="row">{@render name(row)}</th>
							{#each row.numbers as { label, value, unit } (label)}
								<td>{@render amount(value, unit)}</td>
							{/each}
							<td class="strong">{row.cost}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else}
		<div class="stack">
			{#each rows as row (row.year)}
				<article class="card">
					<div class="head">
						<h3>{@render name(row)}</h3>
						<p class="strong"><span class="visually-hidden">{cost} </span>{row.cost}</p>
					</div>
					<dl>
						{#each row.numbers as { label, value, unit } (label)}
							<div>
								<dt>{label}</dt>
								<dd>{@render amount(value, unit)}</dd>
							</div>
						{/each}
					</dl>
				</article>
			{/each}
		</div>
	{/if}
	<p class="note">
		{[m.stats_years_note(), split && m.costs_years_note()].filter(Boolean).join(' ')}
	</p>
</section>

<style>
	section {
		container-type: inline-size;
	}
	h2 {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	article {
		padding: 0.875rem var(--space-4);
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	h3,
	.head p {
		margin: 0;
	}
	h3 {
		font-size: 1.25rem;
		font-weight: 800;
	}
	.name {
		display: inline-flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0 var(--space-2);
	}
	.strong {
		font-weight: 700;
	}
	.strong,
	dd,
	td,
	h3,
	tbody th {
		font-variant-numeric: tabular-nums;
	}
	dl {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 7.5rem), 1fr));
		gap: var(--space-3);
		margin: var(--space-3) 0 0;
	}
	dt {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	dd {
		margin: 0;
	}
	.number {
		font-size: var(--text-body);
	}
	.unit {
		color: var(--text-secondary);
		font-size: 0.875rem;
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th,
	td {
		padding: var(--space-3) var(--space-4);
		text-align: end;
		white-space: nowrap;
	}
	th:first-child {
		text-align: start;
	}
	thead th {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
		font-weight: 600;
		white-space: normal;
	}
	tbody tr {
		border-top: 1px solid var(--separator);
	}
	.note {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.note {
		margin-top: var(--space-3);
		font-size: var(--text-footnote);
	}
	/* Beside the dates: the numbers alone, the currency stands with the total. */
	@container (max-width: 46rem) {
		th,
		td {
			padding-inline: var(--space-2);
		}
		th:first-child {
			padding-inline-start: var(--space-4);
		}
		td:last-child,
		thead th:last-child {
			padding-inline-end: var(--space-4);
		}
		td {
			position: relative;
		}
		td .unit {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
	}
</style>
