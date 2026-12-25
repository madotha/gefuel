<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { MAP_GUIDE } from '#lib/about/links.ts';
	import { api, type MapAdministration, type MapCountry } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { ServerAction } from '#lib/sharing/action.svelte.ts';
	import { Button, Cell, Disclosure, ListGroup, Notice } from '#lib/ui/index.ts';
	import {
		countryName,
		countryState,
		isLoading,
		percentOf,
		roomFor,
		sizeText,
		sortCountries
	} from './maps.ts';

	/** The maps of countries on this server: what is there, what is being fetched, and what else there is. */

	const POLL_MS = 2000;

	let maps = $state.raw<MapAdministration | null>(null);
	/** The country whose removal has to be confirmed. */
	let removing = $state('');
	const action = new ServerAction();

	const room = $derived(maps && roomFor(maps));
	const countries = $derived(sortCountries(maps?.countries ?? []));
	const loading = $derived(maps?.countries.some(isLoading) ?? false);

	const load = () => action.run(async () => void (maps = await api.mapAdministration()));
	onMount(load);

	const change = (work: (code: string) => Promise<MapAdministration>, { code }: MapCountry) =>
		action.run(async () => {
			removing = '';
			maps = await work(code);
		});

	// While something is being fetched: how far it is.
	let timer: ReturnType<typeof setInterval> | undefined;
	$effect(() => {
		if (!loading) return;
		timer = setInterval(() => {
			if (document.visibilityState !== 'visible' || action.busy) return;
			// A lost answer: the next one is on its way.
			void api.mapAdministration().then(
				(answer) => {
					// A tap meanwhile has the newer answer.
					if (!action.busy) maps = answer;
				},
				() => undefined
			);
		}, POLL_MS);
		return () => clearInterval(timer);
	});
	onDestroy(() => clearInterval(timer));

	/** Several rows have the same button: a screen reader hears of which country. */
	const named = (text: string, { code }: MapCountry) =>
		m.admin_map_action({ action: text, country: countryName(code) });
</script>

{#snippet button(text: string, country: MapCountry, run: () => void)}
	<Button
		variant="tinted"
		aria-label={named(text, country)}
		aria-disabled={action.busy}
		onclick={run}
	>
		{text}
	</Button>
{/snippet}

{#snippet row(country: MapCountry)}
	{const state = $derived(countryState(country, room))}
	{const percent = $derived(percentOf(country))}
	<Cell>
		<div class="country">
			<div class="words">
				<span>{countryName(country.code)}</span>
				<span class={['state', { bad: state.bad }]}>{state.text}</span>
				{#if country.download?.state === 'running'}
					<progress max="100" value={percent ?? undefined} aria-label={countryName(country.code)}
					></progress>
				{/if}
				{#if removing === country.code}
					<span class="state">{m.admin_map_remove_confirm()}</span>
				{/if}
			</div>
			<div class="buttons">
				{#if removing === country.code}
					<Button variant="danger" onclick={() => void change(api.removeMap, country)}>
						{m.admin_map_remove()}
					</Button>
					<Button variant="tinted" onclick={() => (removing = '')}>{m.action_cancel()}</Button>
				{:else if isLoading(country)}
					{@render button(
						m.action_cancel(),
						country,
						() => void change(api.cancelMapDownload, country)
					)}
				{:else}
					{#if state.fetch && maps?.folder === 'ready'}
						{@render button(
							country.download
								? m.action_retry()
								: state.fetch === 'update'
									? m.admin_map_update()
									: m.admin_map_download(),
							country,
							() => void change(api.startMapDownload, country)
						)}
					{/if}
					{#if country.map && maps?.folder === 'ready'}
						{@render button(m.admin_map_remove(), country, () => (removing = country.code))}
					{:else if country.download}
						{@render button(
							m.action_close(),
							country,
							() => void change(api.cancelMapDownload, country)
						)}
					{/if}
				{/if}
			</div>
		</div>
	</Cell>
{/snippet}

{#if maps}
	{#if maps.folder !== 'ready'}
		<Notice tone="warning">
			{maps.folder === 'missing' ? m.admin_map_missing() : m.admin_map_read_only()}
		</Notice>
		<ListGroup>
			<Cell
				label={m.admin_map_guide()}
				href={MAP_GUIDE}
				external={m.admin_map_new_tab()}
				icon="help"
			/>
		</ListGroup>
	{/if}
	{#if maps.folder !== 'missing'}
		{#if countries.used.length > 0}
			<ListGroup id="map-countries" header={m.admin_map_countries()}>
				{#each countries.used as country (country.code)}{@render row(country)}{/each}
			</ListGroup>
		{:else}
			<p class="note">{m.admin_map_no_country()}</p>
		{/if}
		{#if maps.folder === 'ready'}
			<div class="card">
				<Disclosure
					label={countries.used.length > 0 ? m.admin_map_more() : m.admin_map_countries()}
					hint={room === null
						? undefined
						: m.admin_map_space({ free: sizeText(room), source: maps.source })}
				>
					<ListGroup>
						{#each countries.others as country (country.code)}{@render row(country)}{/each}
					</ListGroup>
				</Disclosure>
			</div>
		{/if}
	{/if}
{/if}
{#if action.message}
	<Notice>{action.message}</Notice>
	{#if !maps}<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>{/if}
{/if}

<style>
	.country {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
		width: 100%;
		min-width: 0;
		padding-block: var(--space-1);
	}
	.words {
		display: flex;
		flex: 1 1 9rem;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.state,
	.note {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	.note {
		padding-inline: var(--space-1);
		margin-block: var(--space-3);
	}
	.bad {
		color: var(--danger);
		font-weight: 600;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	progress {
		width: 100%;
		height: 0.5rem;
		margin-top: var(--space-2);
		accent-color: var(--accent);
	}
</style>
