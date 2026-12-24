<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type Vehicle, type VehicleYears } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { formatConsumption, formatExact, formatLitres } from '#lib/history/stops.ts';
	import { formatFixed } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, EmptyState, Icon, Notice, StatusPill } from '#lib/ui/index.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';

	/** The vehicle's numbers per year: cards on the phone, a table on the desktop. */
	interface Props {
		/** Another vehicle needs another instance ({#key}): numbers never stand under the wrong name. */
		vehicle: Vehicle;
	}

	let { vehicle }: Props = $props();

	let answer = $state.raw<VehicleYears | null>(null);
	let problem = $state('');
	let request = 0;
	let lookedAgain = false;

	async function load(id: string) {
		const mine = (request += 1);
		try {
			const found = await api.vehicleYears(id);
			if (mine !== request) return;
			answer = found;
			problem = '';
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			problem = failureMessage(failure);
			// Deleted, or no longer shared: ask once which vehicles there are now.
			if (failure.kind === 'problem' && failure.status === 404 && !lookedAgain) {
				lookedAgain = true;
				await invalidateAll();
			}
		}
	}

	// `vehicle` is a new object after every refresh of the page's data, so this also runs then.
	$effect(() => {
		void load(vehicle.id);
		return () => {
			// A late answer of the previous request is ignored.
			request += 1;
		};
	});

	const thisYear = Number(localDate().slice(0, 4));

	const rows = $derived(
		(answer?.years ?? []).map((year) => ({
			year: String(year.year),
			running: year.year === thisYear,
			cost: `${formatExact(year.paid_total)} ${answer?.currency}`,
			numbers: [
				{
					label: m.stats_km(),
					value: year.driven_km && formatFixed(year.driven_km, 0),
					unit: 'km'
				},
				{
					label: m.detail_consumption(),
					value: year.l_per_100km && formatConsumption(year.l_per_100km),
					unit: 'L/100 km'
				},
				{
					label: m.stats_cost_per_100(),
					value: year.cost_per_100km && formatExact(year.cost_per_100km),
					unit: answer?.currency
				},
				{ label: m.stop_litres(), value: formatLitres(year.volume_l), unit: m.unit_litre() },
				{ label: m.stats_stops(), value: String(year.stop_count), unit: '' }
			]
		}))
	);
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void load(vehicle.id);
	}}
/>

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

{#if problem}
	<Notice tone={answer ? 'info' : 'error'}>
		{answer ? m.home_summary_stale({ reason: problem }) : problem}
	</Notice>
	<div class="actions">
		<Button variant="tinted" onclick={() => load(vehicle.id)}>{m.action_retry()}</Button>
	</div>
{/if}

{#if answer === null}
	{#if !problem}<p class="quiet" role="status">{m.stats_loading()}</p>{/if}
{:else if rows.length === 0}
	<EmptyState
		title={m.home_first_stop_title()}
		text={canLog(vehicle)
			? m.stats_empty_text({ vehicle: vehicle.name })
			: m.home_first_stop_read_only({ vehicle: vehicle.name })}
		action={canLog(vehicle) ? add : undefined}
	/>
{:else}
	<section aria-labelledby="years">
		<h2 id="years">{m.stats_years_title()}</h2>
		{#if desktop.current}
			<div class="card">
				<table aria-labelledby="years">
					<thead>
						<tr>
							<th scope="col">{m.stats_year()}</th>
							{#each rows[0].numbers as { label } (label)}<th scope="col">{label}</th>{/each}
							<th scope="col">{m.stats_cost()}</th>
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
							<p class="strong"><span class="visually-hidden">{m.stats_cost()} </span>{row.cost}</p>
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
		<p class="note">{m.stats_years_note()}</p>
	</section>
{/if}

{#snippet add()}
	<Button variant="light" size="large" href={resolve('/add')}>
		<Icon name="plus" size={20} weight={2.6} />
		{m.nav_add()}
	</Button>
{/snippet}

<style>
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
	.quiet,
	.note {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.note {
		margin-top: var(--space-3);
		font-size: var(--text-footnote);
	}
	.actions {
		margin-bottom: var(--space-4);
	}
</style>
