<script lang="ts" generics="N extends StatName">
	import type { Snippet } from 'svelte';
	import { goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type PeriodChoice,
		type StatAnswers,
		type StatName,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { formatWallTime } from '#lib/number.ts';
	import { savedStat, saveStat, unreachable } from '#lib/offline/cache.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, desktop, Disclosure, EmptyState, Icon, Notice } from '#lib/ui/index.ts';
	import { canLog, noStopText } from '#lib/vehicles/vehicles.ts';
	import { spanText } from './period.ts';
	import StatRows from './StatRows.svelte';
	import type { StatView } from './view.ts';

	/** What a statistic says about a vehicle in a period: asks the server, or shows what the device has. */
	interface Props {
		/** Another vehicle needs another instance ({#key}): numbers never stand under the wrong name. */
		vehicle: Vehicle;
		name: N;
		period: PeriodChoice;
		view: (answer: StatAnswers[N]) => StatView;
		chart: Snippet<[answer: StatAnswers[N]]>;
		empty: (vehicle: string) => string;
		/** What the answer says about the page itself: the years with a stop, newest first, and whether it has anything for this vehicle. */
		ontold: (told: { years: number[]; offered: boolean }) => void;
	}

	let { vehicle, name, period, view, chart, empty, ontold }: Props = $props();

	interface Answered {
		answer: StatAnswers[N];
		/** The period asked for. */
		of: PeriodChoice;
		/** When it came (milliseconds since 1970). */
		at: number;
	}
	let shown = $state.raw<Answered | null>(null);
	let problem = $state('');
	let request = 0;
	let lookedAgain = false;
	/** The date of the device when it was asked last. */
	let today = $state(localDate());
	let open = $state(desktop.current);

	const user = () => page.data.me?.id as string | undefined;

	function show(found: Answered) {
		shown = found;
		ontold({ years: found.answer.period.years, offered: !view(found.answer).notOffered });
	}

	async function load(id: string, of: PeriodChoice) {
		const mine = (request += 1);
		today = localDate();
		try {
			const answer = await api.stat(id, name, today, of);
			if (mine !== request) return;
			show({ answer, of, at: Date.now() });
			problem = '';
			lookedAgain = false;
			const account = user();
			if (account !== undefined) void saveStat(account, id, name, of, answer);
		} catch (caught) {
			if (mine !== request) return;
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			// The numbers of another period do not stand in.
			if (shown?.of !== of) {
				const account = user();
				const saved =
					account !== undefined && unreachable(failure)
						? await savedStat(account, id, name, of)
						: null;
				if (mine !== request) return;
				if (saved) show({ ...saved, of });
				else shown = null;
			}
			const gone = failure.kind === 'problem' && failure.status === 404;
			// The vehicle is still there: then it is the page that this server does not have.
			if (gone && lookedAgain) ontold({ years: [], offered: false });
			problem =
				failure.kind === 'validation'
					? m.home_clock_wrong()
					: gone && lookedAgain
						? m.stat_needs_server()
						: failureMessage(failure);
			// Deleted, or no longer shared: ask once which vehicles there are now.
			if (gone && !lookedAgain) {
				lookedAgain = true;
				await invalidateAll();
			}
		}
	}

	// `vehicle` is a new object after every refresh of the page's data (a new stop), so this also runs then.
	$effect(() => {
		void load(vehicle.id, period);
		return () => {
			// A late answer of the previous request is ignored.
			request += 1;
		};
	});

	function retry() {
		problem = '';
		// Everything runs on what is stored: the account first, then this loads by itself.
		if (page.data.offline === true) void refreshAll();
		else void load(vehicle.id, period);
	}

	/** Until the numbers of the new period are there, the old ones stay, with their own dates, and step back, also below a problem. */
	const waiting = $derived(shown !== null && shown.of !== period);
	const said = $derived(shown && view(shown.answer));
	/** The clock on the wall of this device. */
	const asOf = $derived.by(() => {
		if (shown === null) return '';
		const at = new Date(shown.at);
		return formatWallTime(new Date(shown.at - at.getTimezoneOffset() * 60_000).toISOString());
	});
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void load(vehicle.id, period);
	}}
/>

{#if problem}
	<div class="problem">
		<Notice tone={shown ? 'info' : 'error'}>
			{shown
				? m.stat_as_of({ reason: problem, date: asOf })
				: m.home_summary_failed({ reason: problem })}
		</Notice>
		<Button variant={shown ? 'tinted' : undefined} onclick={retry}>{m.action_retry()}</Button>
	</div>
{/if}

{#if shown === null || said === null}
	{#if !problem}<p class="quiet" role="status">{m.stat_loading()}</p>{/if}
{:else if !shown.answer.period.stops}
	<EmptyState
		title={m.home_first_stop_title()}
		text={canLog(vehicle) ? empty(vehicle.name) : noStopText(vehicle)}
		action={canLog(vehicle) ? add : undefined}
	/>
{:else if said.notOffered}
	<EmptyState title={said.notOffered.title} text={said.notOffered.text} />
{:else}
	<div class="sides">
		<div class={['parts', { waiting, two: said.table !== null }]} aria-busy={waiting}>
			<div class="stack">
				<section class="card main" aria-labelledby="stat-number">
					<div class="top">
						<h2 id="stat-number">{said.number?.label ?? m.home_no_value()}</h2>
						<p>{spanText(shown.answer.period, today)}</p>
					</div>
					{#if said.number}
						<p class="value">
							<span class="number">{said.number.value}</span>
							<span class="unit">{said.number.unit}</span>
						</p>
						<p class="base">{said.number.base}</p>
						{#if said.compared}
							<p class="compared">
								{said.compared.label}: <strong>{said.compared.value}</strong>
								{#if said.compared.words}<span class="words">{said.compared.words}</span>{/if}
							</p>
						{/if}
					{:else}
						<p class="missing">{said.missing}</p>
					{/if}
					{#if said.table || said.list}<div class="chart">{@render chart(shown.answer)}</div>{/if}
				</section>
				{#if desktop.current}{@render notes(said.notes)}{/if}
			</div>
			{#if said.facts.length > 0 || said.table || !desktop.current}
				<div class="stack">
					{#if said.facts.length > 0}
						<section class="card facts" aria-label={m.stat_facts()}>
							<dl>
								{#each said.facts as { label, value, more } (label)}
									<div>
										<dt>{label}</dt>
										<dd>
											{#if value === '–'}
												<span aria-hidden="true">–</span><span class="visually-hidden">
													{m.home_no_value()}
												</span>
											{:else}{value}{/if}
											{#if more}<span class="more">{more}</span>{/if}
										</dd>
									</div>
								{/each}
							</dl>
						</section>
					{/if}
					{#if !desktop.current}{@render notes(said.notes)}{/if}
					{#if said.table}
						<div class="card">
							<Disclosure label={m.stat_as_table()} hint={said.table.hint} bind:open>
								<StatRows table={said.table} />
							</Disclosure>
						</div>
					{/if}
				</div>
			{/if}
		</div>
	</div>
{/if}

{#snippet notes(all: string[])}
	{#if all.length > 0}
		<div class="notes">
			{#each all as note (note)}<p>{note}</p>{/each}
		</div>
	{/if}
{/snippet}
{#snippet add()}
	<Button variant="light" size="large" href={resolve('/add')}>
		<Icon name="plus" size={20} weight={2.6} />
		{m.nav_add()}
	</Button>
{/snippet}

<style>
	.sides {
		container-type: inline-size;
	}
	.parts {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-items: start;
		gap: var(--space-3);
	}
	.parts > :global(*) {
		min-width: 0;
	}
	/* A quick answer shows no step in between. */
	.waiting {
		opacity: 0.5;
		transition: opacity 0.2s 0.15s;
	}
	/* The chart at the left, facts and table at the right, as long as an open sheet leaves room for both. */
	@container (min-width: 54rem) {
		.two {
			grid-template-columns: minmax(0, 5fr) minmax(0, 3fr);
			gap: 1rem;
		}
	}
	.main,
	.facts {
		min-width: 0;
		padding: 0.875rem var(--space-4);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	h2 {
		margin: 0;
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.top p,
	.base,
	.quiet,
	.notes,
	.unit,
	.more,
	dt {
		color: var(--text-secondary);
	}
	.top p,
	.base,
	.notes {
		font-size: var(--text-footnote);
	}
	.value {
		margin-top: var(--space-1);
		overflow-wrap: anywhere;
	}
	.number {
		font-size: var(--number-total);
		line-height: 1.2;
	}
	.unit {
		font-weight: 600;
	}
	.missing {
		margin-top: var(--space-2);
	}
	.compared {
		margin-top: var(--space-2);
		font-size: var(--text-callout);
	}
	.words {
		white-space: nowrap;
	}
	.words::before {
		content: '· ';
	}
	.chart {
		margin-top: var(--space-4);
		padding-top: var(--space-3);
		border-top: 0.5px solid var(--separator);
	}
	dl {
		margin: 0;
	}
	dl div {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
		padding-block: var(--space-1);
		font-size: var(--text-callout);
	}
	/* The name gives way first: "518 km, 26. Jan. 2025" stays in one line. Very large text puts the value below it. */
	dt {
		flex: 1 1 5.5rem;
	}
	dd {
		margin: 0 0 0 auto;
		font-weight: 600;
		font-variant-numeric: tabular-nums;
		text-align: end;
	}
	.more {
		display: block;
		/* A fact may say two things, each in a line of its own. */
		white-space: pre-line;
		font-size: var(--text-footnote);
		font-weight: 400;
	}
	.notes {
		display: grid;
		gap: var(--space-2);
		padding-inline: var(--space-1);
	}
	.quiet {
		padding-inline: var(--space-1);
	}
	.problem {
		margin-bottom: var(--space-4);
	}
</style>
