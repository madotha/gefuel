<script lang="ts">
	import { onMount } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, redirectFor, type StoredImport } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { reloadEntries } from '#lib/history/remove.ts';
	import { formatDate } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { localDate } from '#lib/stops/form.ts';
	import { Button, Cell, ListGroup, Notice, Sheet } from '#lib/ui/index.ts';
	import { ownChange } from '#lib/vehicles/access.ts';
	import { stops } from './texts.ts';

	/** "Earlier imports" with their undo, and the question before it. */
	let { onundone }: { onundone: (id: string) => void } = $props();

	let list = $state.raw<StoredImport[] | null>(null);
	let message = $state('');
	let notice = $state('');
	let busy = $state(false);
	let problem = $state('');
	/** Stays while the sheet leaves. */
	let asked = $state.raw<StoredImport | null>(null);
	let opener = $state<HTMLElement | null>(null);

	const open = $derived(page.state.importUndo !== undefined && asked !== null);

	export async function load(): Promise<void> {
		try {
			list = await api.imports();
			message = '';
		} catch (caught) {
			const failure = failureOf(caught);
			// Without a connection the page is still good for reading a file.
			if (failure.kind !== 'network') message = failureMessage(failure);
		}
	}
	onMount(() => void load());

	/** Asks whether an import is to be undone; with the numbers of this moment. */
	export async function ask(id: string, button: HTMLElement): Promise<void> {
		opener = button;
		notice = problem = message = '';
		try {
			asked = await api.storedImport(id);
			await pushState('', { ...page.state, importUndo: id });
		} catch (caught) {
			message = failureMessage(failureOf(caught));
		}
	}

	function close() {
		if (open && !busy) history.back();
	}

	const parts = $derived(asked?.vehicles.filter(({ can_undo }) => can_undo) ?? []);
	const remaining = $derived(parts.reduce((sum, part) => sum + (part.remaining ?? 0), 0));
	const changed = $derived(parts.reduce((sum, part) => sum + (part.changed ?? 0), 0));

	async function undo() {
		if (busy || !asked) return;
		busy = true;
		problem = '';
		const { id } = asked;
		const removed = parts.filter(({ removes_vehicle }) => removes_vehicle);
		// The vehicles that go with it are no news for the person who does it.
		const send = removed.reduce<() => Promise<unknown>>(
			(next, { vehicle_id }) =>
				() =>
					ownChange.during(vehicle_id, next),
			() => api.undoImport(id)
		);
		try {
			await send();
			notice = m.import_undone();
			opener = null;
			busy = false;
			close();
			onundone(id);
			await Promise.all([load(), reloadEntries(), refreshAll()]);
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else problem = failureMessage(failure);
		} finally {
			busy = false;
		}
	}

	const day = (instant: string) => formatDate(localDate(new Date(instant)));
	const count = (stored: StoredImport) =>
		stored.vehicles.reduce((sum, vehicle) => sum + vehicle.fuel_stops, 0);
	const hint = (stored: StoredImport): string =>
		[
			stops(count(stored)),
			stored.vehicles.map(({ vehicle_name }) => vehicle_name ?? m.import_vehicle_gone()).join(', '),
			...(stored.own ? [] : [m.import_by_other()])
		].join(' · ');
</script>

{#if notice}<Notice tone="info">{notice}</Notice>{/if}
{#if message}<Notice>{message}</Notice>{/if}
{#if list && list.length > 0}
	<ListGroup id="earlier-imports" header={m.import_earlier()}>
		{#each list as stored (stored.id)}
			<Cell label={day(stored.created_at)} hint={hint(stored)}>
				{#if stored.vehicles.some(({ can_undo }) => can_undo)}
					<Button
						variant="plain"
						aria-label={m.import_undo_of({ date: day(stored.created_at) })}
						aria-haspopup="dialog"
						onclick={(event) => void ask(stored.id, event.currentTarget as HTMLElement)}
					>
						{m.action_undo()}
					</Button>
				{:else if stored.vehicles.every(({ undone_at }) => undone_at)}
					<span class="gone">{m.import_undone_short()}</span>
				{/if}
			</Cell>
		{/each}
	</ListGroup>
{/if}

<Sheet
	{open}
	title={asked ? m.import_undo_title({ date: day(asked.created_at) }) : ''}
	closeLabel={m.action_close()}
	onclose={close}
	returnFocus={opener}
>
	<p>
		{remaining === 1 ? m.import_undo_one() : m.import_undo_text({ count: String(remaining) })}
		{#if changed > 0}{m.import_undo_changed({ count: String(changed) })}{/if}
	</p>
	{#each parts as part (part.vehicle_id)}
		<p>
			{part.removes_vehicle
				? m.import_undo_removes({ vehicle: part.vehicle_name ?? '' })
				: m.import_undo_keeps({ vehicle: part.vehicle_name ?? '' })}
		</p>
	{/each}
	{#if problem}<Notice>{problem}</Notice>{/if}
	<Button variant="danger" size="large" disabled={busy} onclick={undo}>
		{busy ? m.import_undoing() : m.import_undo_action()}
	</Button>
	<Button variant="tinted" size="large" disabled={busy} onclick={close}>
		{m.action_cancel()}
	</Button>
</Sheet>

<style>
	.gone {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
</style>
