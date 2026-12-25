<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { beforeNavigate, goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import {
		api,
		failureOf,
		redirectFor,
		type Failure,
		type FuelStop,
		type NextStop
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { batch } from '#lib/history/batch.svelte.ts';
	import { selection } from '#lib/history/selection.svelte.ts';
	import { markBody } from '#lib/history/edit.ts';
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
	import { closeStop, openId, openStop } from '#lib/history/open.ts';
	import { rows } from '#lib/history/rows.svelte.ts';
	import { formatDay, formatMoment } from '#lib/history/stops.ts';
	import { hold } from '#lib/leave.ts';
	import {
		Button,
		desktop,
		Icon,
		InfoCard,
		Movable,
		Notice,
		Sheet,
		TopBar
	} from '#lib/ui/index.ts';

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
			if (here || leaving || batch.hasDeleted(known[0])) return;
			if (found?.stop.id !== known[0]) found = stopHistory.find(known[1], known[0]) ?? undefined;
			void load();
		});
	});

	// ---- Editing: a view of its own in the history, so "Cancel" and the back gesture close it ----

	const writable = $derived(vehicle !== null && canLog(vehicle));
	let editing = $state(false);
	let editor = $state<{ edited: () => boolean; focus?: () => void }>();
	/** The form is closed on purpose: nothing asks any more. */
	let closing = false;
	/** Where the user wanted to go when the question came up. */
	let then: (() => void) | null = null;

	$effect(() => {
		const view = page.state.stop;
		// After a reload under the form for a new stop the state is there before the stop is.
		void writable;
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

	beforeNavigate((navigation) => {
		if (!editing || closing || !editor?.edited()) return;
		// Closing or reloading the browser tab with unsaved changes.
		if (navigation.type === 'leave') navigation.cancel();
		// Several steps back at once. One step only closes the form, see above.
		else if (navigation.type === 'popstate' && navigation.to?.url.pathname !== page.url.pathname) {
			const { delta } = navigation;
			navigation.cancel();
			// The browser has gone already and is sent back; then there is a place for the question.
			addEventListener('popstate', () => setTimeout(() => ask(() => history.go(delta + 1))), {
				once: true
			});
		}
	});

	// On the desktop the page beside the form stays usable: links, other rows and vehicles ask here first.
	$effect(() => {
		if (editing) return hold(ask);
	});

	/** Closes the form and goes on; with unsaved changes only when the user says so. */
	function ask(next: () => void) {
		if (!editing) next();
		else if (editor?.edited()) {
			then = next;
			pushState('', { ...page.state, stop: 'discard' });
		} else void closeForm().then(next);
	}

	const edit = () => pushState('', { stop: 'edit' });

	function stay() {
		then = null;
		history.back();
	}

	async function discard() {
		const next = then;
		then = null;
		await closeForm();
		next?.();
	}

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
		if (!editing) {
			if (desktop.current) closeStop();
			else leave();
		} else if (editor?.edited()) pushState('', { stop: 'discard' });
		else void closeForm();
	}

	// The form takes the place of the page (and the other way round): start at its top, also for screen readers.
	let shownForm = false;
	$effect(() => {
		if (editing === shownForm) return;
		shownForm = editing;
		void tick().then(() => {
			if (desktop.current) {
				if (editing && editor?.focus) editor.focus();
				else sheet?.focusTitle();
				return;
			}
			focusTitle();
			window.scrollTo(0, 0);
		});
	});

	function focusTitle() {
		if (desktop.current) return sheet?.focusTitle();
		const heading = document.querySelector<HTMLElement>('main h1');
		if (!heading) return;
		heading.tabIndex = -1;
		heading.focus({ preventScroll: true });
	}

	const keep = (stop: FuelStop) => {
		if (found) found = { ...found, stop };
	};

	async function saved(stop: FuelStop) {
		keep(stop);
		// Their own change is none that somebody else made meanwhile.
		selection.see(stop);
		await closeForm();
		toast.show({ text: savedText(stop) });
		void reloadStops();
	}

	/** A corrected stop: like a new one, the dashboard shows what became of it; on the desktop the table. */
	async function corrected(text: string) {
		leaving = true;
		await closeForm();
		toast.show({ text, ms: 10_000 });
		if (desktop.current) {
			closeStop();
			await reloadStops();
			return;
		}
		await goto(resolve('/'), { replaceState: true, invalidateAll: true });
	}

	async function discardWaiting(entry: OutboxEntry) {
		leaving = true;
		try {
			await outbox.discard(entry);
			if (desktop.current) closeStop();
			else await goto(resolve('/history'), { replaceState: true });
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

	// ---- "A stop before this one is missing": one tap on the quiet line of the page, with a way back ----

	let marking = $state(false);

	async function mark(on: string, stop: FuelStop, missed: boolean) {
		if (marking || deleting) return;
		const body = markBody(stop, vehicle?.currency ?? stop.currency, missed);
		// The form says what is wrong with it.
		if (body === null) {
			await edit();
			return;
		}
		marking = true;
		message = '';
		const here = () => found?.stop.id === stop.id;
		try {
			const answer = await api.updateFuelStop(on, stop.id, body);
			if (here()) {
				keep(answer);
				await tick();
				// The button went with its question.
				if (document.activeElement === document.body) focusTitle();
			}
			selection.see(answer);
			toast.show({
				text: missed ? m.stop_trip_marked() : m.detail_mark_undone(),
				action: missed ? { label: m.action_undo(), run: () => mark(on, answer, false) } : undefined,
				ms: 10_000
			});
			void reloadStops();
		} catch (caught) {
			const problem = failureOf(caught);
			const target = redirectFor(problem);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const code = problem.kind === 'problem' ? problem.code : '';
			const text = code === 'forbidden' ? m.detail_no_access() : failureMessage(problem);
			if (here()) message = text;
			else toast.show({ text, ms: 12_000 });
			// Changed, deleted or no longer shared meanwhile: show what there is now.
			if (problem.kind === 'problem') void refreshAll();
		} finally {
			marking = false;
		}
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
		if (desktop.current) {
			closeStop();
			// The table was there all the time, with the totals and the consumption from before.
			void stopHistory.refresh();
		} else if (origin() === '/history') history.back();
		else await goto(resolve('/history'), { replaceState: true });
	}

	// ---- The desktop: the stop in the sheet beside the table ----

	let sheet = $state<Sheet>();
	/** Where the content stands: in the page, or in the sheet. */
	let place = $state<HTMLElement>();

	const list = $derived(rows.stops ?? []);
	const at = $derived(list.findIndex((stop) => stop.id === id));
	const title = $derived(editing ? m.detail_edit_title() : m.detail_title());
	const shown = $derived(
		waiting ? (list[at] ?? null) : found && vehicle && found.stop.id === id ? found.stop : null
	);
	const note = $derived.by(() => {
		if (!shown) return undefined;
		const name = vehicle?.name ?? waiting?.vehicle_name;
		if (editing) return [formatDay(shown.local_date), name].filter(Boolean).join(' · ');
		const other = vehicle !== null && vehicle.id !== stopHistory.vehicle;
		return other ? `${formatMoment(shown.occurred_at)} · ${name}` : formatMoment(shown.occurred_at);
	});

	/** The arrows keep the focus; a row that was clicked leads into the sheet. */
	let stepped = false;
	let before = untrack(() => id);
	$effect(() => {
		if (id === before) return;
		before = id;
		message = '';
		if (!stepped) void tick().then(() => sheet?.focusTitle());
		stepped = false;
	});

	async function step(by: -1 | 1) {
		// Two quick taps are two steps, also while the first one still loads.
		const place = () => list.findIndex((stop) => stop.id === openId());
		const from = place();
		if (from === -1) return;
		let next = list[from + by];
		if (!next && by === 1 && stopHistory.next !== null) {
			await stopHistory.more();
			next = list[place() + 1];
		}
		if (!next) return;
		stepped = true;
		openStop(next.id);
	}
</script>

{#snippet discardQuestion()}
	<Sheet
		open={page.state.stop === 'discard'}
		title={m.detail_discard_title()}
		closeLabel={m.action_close()}
		onclose={stay}
	>
		<p>{m.detail_discard_text()}</p>
		<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
		<Button variant="tinted" onclick={stay}>{m.stop_discard_stay()}</Button>
	</Sheet>
{/snippet}

{#snippet arrows()}
	{#if !editing}
		<span class="arrows">
			<button
				type="button"
				aria-label={m.detail_newer()}
				aria-disabled={at <= 0}
				onclick={() => step(-1)}
			>
				<Icon name="up" size={20} weight={2.4} />
			</button>
			<button
				type="button"
				aria-label={m.detail_older()}
				aria-disabled={at === -1 || (at === list.length - 1 && stopHistory.next === null)}
				onclick={() => step(1)}
			>
				<Icon name="down" size={20} weight={2.4} />
			</button>
		</span>
	{/if}
{/snippet}

{#if data.me}
	<Movable to={place}>
		{#if correcting && editing}
			<CorrectStop
				bind:this={editor}
				entry={correcting}
				vehicles={vehicles ?? []}
				onsaved={(stop) => corrected(stop ? savedText(stop) : m.sync_done_one())}
				onkept={(entry) => corrected(keptText(entry))}
				oncancel={desktop.current ? back : undefined}
			/>
		{:else if waiting}
			<WaitingDetails
				entry={waiting}
				{vehicles}
				oncorrect={edit}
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
					oncancel={desktop.current ? back : undefined}
				/>
			{:else if found && vehicle}
				<StopDetails
					stop={found.stop}
					{vehicle}
					busy={marking}
					onmark={writable
						? () => {
								if (found) void mark(found.vehicle, found.stop, true);
							}
						: undefined}
				/>
				{#if writable}
					{#if message}<Notice>{message}</Notice>{/if}
					<div class="end">
						<Button variant="tinted" size="large" onclick={edit}>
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
				{:else}
					<p class="quiet">{m.detail_read_only()}</p>
				{/if}
			{:else if !failure}
				<p class="quiet" role="status">{m.detail_loading()}</p>
			{/if}
		{/if}
	</Movable>

	{#if desktop.current}
		<Sheet
			bind:this={sheet}
			open
			beside
			{title}
			{note}
			tools={arrows}
			closeLabel={m.action_close()}
			onclose={back}
		>
			<div class="place" bind:this={place}></div>
		</Sheet>
	{:else}
		<main class="page">
			<TopBar {title} onback={back} backLabel={editing ? m.action_cancel() : m.action_back()} />
			<div bind:this={place}></div>
		</main>
	{/if}

	<!-- Outside of what moves: an open question would lose its place above the page. -->
	{@render discardQuestion()}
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
{/if}

<style>
	.actions {
		margin-bottom: var(--space-4);
	}
	.quiet {
		padding-inline: var(--space-1);
		color: var(--text-secondary);
	}
	.end {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		margin-top: var(--space-5);
	}
	.place {
		display: flex;
		flex: 1;
		flex-direction: column;
	}
	.arrows {
		display: flex;
	}
	.arrows button {
		display: flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: transparent;
		color: var(--accent-text-glass);
		cursor: pointer;
	}
	.arrows button[aria-disabled='true'] {
		opacity: 0.4;
		cursor: not-allowed;
	}
	/* At the lower edge of the sheet, always in view. */
	@media (min-width: 1100px) {
		.end {
			position: sticky;
			bottom: 0;
			z-index: 2;
			flex-direction: row;
			margin: auto -1.375rem -1.25rem;
			padding: 0.875rem 1.375rem;
			border-top: 1px solid var(--separator);
			background: var(--glass-sheet-solid);
		}
		.end > :global(.danger) {
			flex: 0 0 auto;
			width: auto;
		}
	}
</style>
