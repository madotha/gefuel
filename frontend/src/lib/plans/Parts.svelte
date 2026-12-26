<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		redirectFor,
		type Cost,
		type Failure,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { costsOf, entriesOf } from '#lib/history/entry.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, ListGroup, Notice } from '#lib/ui/index.ts';
	import PartRow from './PartRow.svelte';

	/** Parts, tyres and whatever has a warranty: costs, newest first. */
	let { vehicle }: { vehicle: Vehicle } = $props();

	let parts = $state.raw<Cost[] | null>(null);
	let next = $state<string | null>(null);
	let failure = $state.raw<Failure | null>(null);
	let busy = $state(false);
	let run = 0;

	async function load(before: string | null) {
		const mine = (run += 1);
		busy = true;
		try {
			const page = await api.parts(vehicle.id, before);
			if (mine !== run) return;
			parts = [...(before === null ? [] : (parts ?? [])), ...costsOf(entriesOf(page))];
			next = page.next_cursor ?? null;
			failure = null;
		} catch (caught) {
			if (mine !== run) return;
			failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
		} finally {
			if (mine === run) busy = false;
		}
	}

	$effect(() => {
		void vehicle;
		untrack(() => void load(null));
		return () => {
			run += 1;
		};
	});
</script>

{#if failure}
	<Notice tone={parts ? 'info' : 'error'}>{failureMessage(failure)}</Notice>
	<Button variant="tinted" onclick={() => load(parts ? next : null)}>{m.action_retry()}</Button>
{/if}
{#if parts === null}
	{#if !failure}<p role="status">{m.costs_loading()}</p>{/if}
{:else if parts.length === 0}
	<p>{m.parts_none()}</p>
{:else}
	<ListGroup footer={m.parts_hint()}>
		{#each parts as part (part.id)}<PartRow {part} />{/each}
	</ListGroup>
	{#if next && !failure}
		<Button variant="tinted" size="large" disabled={busy} onclick={() => load(next)}>
			{m.history_more()}
		</Button>
	{/if}
{/if}

<style>
	p {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
</style>
