<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { beforeNavigate, goto, invalidateAll, pushState, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		failureOf,
		redirectFor,
		type Failure,
		type FuelStop,
		type NextStop
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { findStop, type FoundStop } from '#lib/history/find.ts';
	import GapSheet from '#lib/history/GapSheet.svelte';
	import { stopHistory } from '#lib/history/history.svelte.ts';
	import { offerUndo, reloadStops, removeStop } from '#lib/history/remove.ts';
	import StopDetails from '#lib/history/StopDetails.svelte';
	import StopEditor from '#lib/history/StopEditor.svelte';
	import { savedStop, unreachable } from '#lib/offline/cache.ts';
	import CorrectStop from '#lib/offline/CorrectStop.svelte';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { keptText } from '#lib/offline/texts.ts';
	import WaitingDetails from '#lib/offline/WaitingDetails.svelte';
	import { savedText } from '#lib/stops/answers.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo, origin } from '#lib/nav.ts';
	import { Button, InfoCard, Notice, Sheet, TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	const leave = backTo('/history');

	const id = $derived(page.params.id ?? '');
	const account = $derived(data.me?.id);
	const vehicles = $derived(data.vehicles);

	/** null: gone (deleted, or on a vehicle the user does not see); undefined: not known yet. */
	let found = $state.raw<FoundStop | null | undefined>(undefined);
	let failure = $state.raw<Failure | null>(null);
	let run = 0;

	const vehicle = $derived(vehicles?.find((other) => other.id === found?.vehicle) ?? null);
	const gone = $derived(found === null || (found !== undefined && vehicle === null));

	/** The stop is only on this device yet. */
	const waiting = $derived(outbox.find(id));
	/** The refused stop in the form, as it was when the form was opened. */
	let correcting = $state.raw<OutboxEntry | null>(null);
	/** It was discarded or saved, and the page is about to be left. */
	let leaving = false;

	async function load() {
		if (data.vehicles === null) return;
		const mine = (run += 1);
		failure = null;
		// The vehicle it is known to be on, then the active one, then the others.
		const seen = data.vehicles.map((other) => other.id);
		const likely = [found?.vehicle, data.me?.default_vehicle_id].filter(
			(other) => other !== undefined && other !== null && seen.includes(other)
		) as string[];
		const ids = [...new Set([...likely, ...seen])];
		try {
			const answer = await findStop(id, ids);
			if (mine === run) found = answer;
		} catch (caught) {
			if (mine !== run) return;
			failure = failureOf(caught);
			if (found === undefined && account !== undefined && unreachable(failure)) {
				const saved = await savedStop(account, ids, id);
				if (mine !== run) return;
				found = saved ?? undefined;
			}
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
		}
	}

	$effect(() => {
		const known = [id, account] as const;
		void vehicles;
		// Not before it is known whether the stop is on the server at all.
		const here = !outbox.ready || waiting !== null;
		untrack(() => {
			if (here || leaving) return;
			if (found?.stop.id !== known[0]) found = stopHistory.find(known[1], known[0]) ?? undefined;
			void load();
		});
	});

	// ---- Editing: a view of its own in the history, so "Cancel" and the back gesture close it ----

	const writable = $derived(vehicle !== null && canLog(vehicle));
	let editing = $state(false);
	let editor = $state<{ edited: () => boolean }>();
	/** The form is closed on purpose: nothing asks any more. */
	let closing = false;

	$effect(() => {
		const view = page.state.stop;
		untrack(() => {
			if (view !== undefined) {
				if (editing) return;
				correcting = waiting?.state === 'refused' ? waiting : null;
				editing = correcting !== null || writable;
				return;
			}
			if (!editing) return;
			if (!closing && editor?.edited()) {
				// The back gesture has closed the form already: put it back and ask.
				pushState('', { stop: 'edit' });
				pushState('', { stop: 'discard' });
				return;
			}
			closing = false;
			editing = false;
			correcting = null;
		});
	});

	// Closing or reloading the browser tab with unsaved changes.
	beforeNavigate(({ type, cancel }) => {
		if (type === 'leave' && editing && !closing && editor?.edited()) cancel();
	});

	/** Resolves when the page's own history entry is the current one again. */
	function closeForm(): Promise<void> {
		if (page.state.stop === undefined) return Promise.resolve();
		closing = true;
		return new Promise((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.go(page.state.stop === 'discard' ? -2 : -1);
		});
	}

	function back() {
		if (!editing) leave();
		else if (editor?.edited()) pushState('', { stop: 'discard' });
		else void closeForm();
	}

	// The form takes the place of the page (and the other way round): start at its top, also for screen readers.
	let shownForm = false;
	$effect(() => {
		if (editing === shownForm) return;
		shownForm = editing;
		void tick().then(() => {
			const heading = document.querySelector<HTMLElement>('main h1');
			if (!heading) return;
			heading.tabIndex = -1;
			heading.focus({ preventScroll: true });
			window.scrollTo(0, 0);
		});
	});

	const keep = (stop: FuelStop) => {
		if (found) found = { ...found, stop };
	};

	async function saved(stop: FuelStop) {
		keep(stop);
		await closeForm();
		toast.show({ text: savedText(stop) });
		void reloadStops();
	}

	/** A corrected stop: like a new one, the dashboard shows what became of it. */
	async function corrected(text: string) {
		leaving = true;
		await closeForm();
		toast.show({ text, ms: 10_000 });
		await goto(resolve('/'), { replaceState: true, invalidateAll: true });
	}

	async function discardWaiting(entry: OutboxEntry) {
		leaving = true;
		try {
			await outbox.discard(entry);
			await goto(resolve('/history'), { replaceState: true });
		} catch {
			toast.show({ text: m.waiting_store_failed(), ms: 12_000 });
		}
		leaving = false;
	}

	async function lost() {
		await closeForm();
		found = null;
		void reloadStops();
	}

	// ---- Deleting: at once, with a way back in the history. Only a gap in the consumption asks first ----

	let deleting = $state(false);
	let message = $state('');
	/** An attempt without an answer: "not there" then means that it arrived. */
	let unanswered = false;

	/** What the server asked about; `again`: the next stop was changed while the question was open. */
	let gap = $state.raw<{ stop: string; next: NextStop; again: boolean } | null>(null);
	let deleteButton = $state<HTMLElement>();
	const asking = $derived(page.state.deleteStop === true && gap?.stop === id);
	let answering = false;

	function closeGap() {
		// Escape and a tap at the same time must not go back twice.
		if (!asking || answering) return;
		answering = true;
		addEventListener('popstate', () => (answering = false), { once: true });
		history.back();
	}

	/** An answer closes the sheet first, so the deletion ends like one without a question. */
	function answer(onGap: 'just_delete' | NextStop) {
		if (!asking || answering || !found) return;
		const { vehicle: on, stop } = found;
		addEventListener('popstate', () => setTimeout(() => void remove(on, stop, onGap)), {
			once: true
		});
		closeGap();
	}

	async function remove(on: string, stop: FuelStop, onGap: 'ask' | 'just_delete' | NextStop) {
		if (deleting) return;
		deleting = true;
		message = '';
		try {
			await removeStop(on, stop, onGap);
		} catch (caught) {
			const problem = failureOf(caught);
			if (problem.kind === 'problem' && problem.nextStop) {
				// Left meanwhile: the stop is still there, and there is no page to ask on.
				if (page.params.id !== stop.id) return;
				gap = { stop: stop.id, next: problem.nextStop, again: onGap !== 'ask' };
				pushState('', { ...page.state, deleteStop: true });
				return;
			}
			const target = redirectFor(problem);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			if (problem.kind === 'problem' && problem.code === 'forbidden') {
				// May only read now: the page is drawn anew without the buttons.
				message = m.detail_no_access();
				await refreshAll();
				return;
			}
			if (problem.kind !== 'problem' || problem.code !== 'not_found') {
				unanswered ||= problem.kind === 'network';
				message = failureMessage(problem);
				return;
			}
			if (!unanswered) {
				await lost();
				return;
			}
			offerUndo(on, stop);
		} finally {
			deleting = false;
		}
		// In place of the page, which has nothing to show any more.
		if (origin() === '/history') history.back();
		else await goto(resolve('/history'), { replaceState: true });
	}
</script>

{#snippet discardQuestion()}
	<Sheet
		open={page.state.stop === 'discard'}
		title={m.detail_discard_title()}
		closeLabel={m.action_close()}
		onclose={() => history.back()}
	>
		<p>{m.detail_discard_text()}</p>
		<Button variant="danger" onclick={closeForm}>{m.action_discard()}</Button>
		<Button variant="tinted" onclick={() => history.back()}>{m.stop_discard_stay()}</Button>
	</Sheet>
{/snippet}

{#if data.me}
	<main class="page">
		<TopBar
			title={editing ? m.detail_edit_title() : m.detail_title()}
			onback={back}
			backLabel={editing ? m.action_cancel() : m.action_back()}
		/>
		{#if correcting && editing}
			<CorrectStop
				bind:this={editor}
				entry={correcting}
				vehicles={vehicles ?? []}
				onsaved={(stop) => corrected(stop ? savedText(stop) : m.sync_done_one())}
				onkept={(entry) => corrected(keptText(entry))}
			/>
			{@render discardQuestion()}
		{:else if waiting}
			<WaitingDetails
				entry={waiting}
				{vehicles}
				oncorrect={() => pushState('', { stop: 'edit' })}
				ondiscard={() => discardWaiting(waiting)}
			/>
		{:else if vehicles === null}
			<Notice>{m.vehicles_load_failed()}</Notice>
			<div class="actions">
				<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
			</div>
		{:else}
			{#if failure}
				<Notice>{failureMessage(failure)}</Notice>
				<div class="actions">
					<Button variant="tinted" onclick={load}>{m.action_retry()}</Button>
				</div>
			{/if}
			{#if gone}
				<div class="stack">
					<InfoCard icon="fuel" title={m.detail_gone_card()} text={m.detail_gone_text()} />
					<Button size="large" href={resolve('/history')}>{m.detail_gone_action()}</Button>
				</div>
			{:else if found && vehicle && editing}
				<StopEditor
					bind:this={editor}
					stop={found.stop}
					{vehicle}
					onsaved={saved}
					onstale={keep}
					ongone={lost}
					onleave={() => (closing = true)}
				/>
				{@render discardQuestion()}
			{:else if found && vehicle}
				<StopDetails stop={found.stop} {vehicle} />
				{#if writable}
					{#if message}<Notice>{message}</Notice>{/if}
					<div class="end">
						<Button variant="tinted" size="large" onclick={() => pushState('', { stop: 'edit' })}>
							{m.detail_edit()}
						</Button>
						<Button
							variant="danger"
							size="large"
							disabled={deleting}
							onclick={(event) => {
								deleteButton = event.currentTarget;
								if (found) void remove(found.vehicle, found.stop, 'ask');
							}}
						>
							{m.detail_delete()}
						</Button>
					</div>
					{#if gap}
						<GapSheet
							open={asking}
							next={gap.next}
							again={gap.again}
							returnFocus={deleteButton}
							onanswer={answer}
							oncancel={closeGap}
						/>
					{/if}
				{:else}
					<p>{m.detail_read_only()}</p>
				{/if}
			{:else if !failure}
				<p role="status">{m.detail_loading()}</p>
			{/if}
		{/if}
	</main>
{/if}

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
	main > p {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.end {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-top: var(--space-5);
	}
</style>
