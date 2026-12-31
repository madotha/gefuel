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
		type Cost,
		type Failure,
		type FuelStop,
		type NextStop
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { costSavedText, costTitle } from '#lib/costs/answers.ts';
	import CostDetails from '#lib/costs/CostDetails.svelte';
	import CostEditor from '#lib/costs/CostEditor.svelte';
	import { batch } from '#lib/history/batch.svelte.ts';
	import { selection } from '#lib/history/selection.svelte.ts';
	import { markBody } from '#lib/history/edit.ts';
	import { fromRef, isCost, isStop, nouns, type Entry } from '#lib/history/entry.ts';
	import { stationQuery } from '#lib/history/filter.ts';
	import { findEntry, type FoundEntry } from '#lib/history/find.ts';
	import GapSheet from '#lib/history/GapSheet.svelte';
	import { stopHistory } from '#lib/history/history.svelte.ts';
	import { offerUndo, reloadEntries, removeEntry } from '#lib/history/remove.ts';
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
	import { formatDate } from '#lib/number.ts';
	import { onlyReads } from '#lib/vehicles/access.ts';
	import { activeVehicle, canLog, isArchived } from '#lib/vehicles/vehicles.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { backTo, origin } from '#lib/nav.ts';
	import { closeEntry, openEntry, openId } from '#lib/history/open.ts';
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

	// From wherever it was opened: a list of parts, the inbox, the overview.
	const leave = backTo('/history', { from: 'any' });

	/** A fuel stop, or a cost: both have the same page, and the address says which one it is. */
	const ref = $derived(page.params.id ?? '');
	const id = $derived(fromRef(ref).id);
	const cost = $derived(fromRef(ref).cost);
	const account = $derived(data.me?.id);
	const vehicles = $derived(data.vehicles);

	/** null: gone (deleted, or on a vehicle the user does not see); undefined: not known yet. */
	let found = $state.raw<FoundEntry | null | undefined>(undefined);
	let failure = $state.raw<Failure | null>(null);
	let run = 0;

	const vehicle = $derived(vehicles?.find((other) => other.id === found?.vehicle) ?? null);
	const gone = $derived(found === null || (found !== undefined && vehicle === null));

	/** The stop is only on this device yet. */
	const waiting = $derived(cost ? null : outbox.find(id));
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
			const answer = await findEntry(ref, ids);
			if (mine === run) found = answer;
		} catch (caught) {
			if (mine !== run) return;
			failure = failureOf(caught);
			if (!cost && found === undefined && account !== undefined && unreachable(failure)) {
				const saved = await savedStop(account, ids, id);
				if (mine !== run) return;
				found = saved ? { vehicle: saved.vehicle, entry: saved.stop } : undefined;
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
			if (found?.entry.id !== known[0]) found = stopHistory.find(known[1], known[0]) ?? undefined;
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
			if (desktop.current) closeEntry();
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

	const keep = (entry: Entry) => {
		if (found) found = { ...found, entry };
	};

	async function saved(entry: Entry) {
		keep(entry);
		// Their own change is none that somebody else made meanwhile.
		selection.see(entry);
		await closeForm();
		toast.show({ text: isCost(entry) ? costSavedText(entry) : savedText(entry) });
		void reloadEntries();
	}

	/** A corrected stop: like a new one, the dashboard shows what became of it; on the desktop the table. */
	async function corrected(text: string) {
		leaving = true;
		await closeForm();
		toast.show({ text, ms: 10_000 });
		if (desktop.current) {
			closeEntry();
			await reloadEntries();
			return;
		}
		await goto(resolve('/'), { replaceState: true, invalidateAll: true });
	}

	async function discardWaiting(entry: OutboxEntry) {
		leaving = true;
		try {
			await outbox.discard(entry);
			if (desktop.current) closeEntry();
			else await goto(resolve('/history'), { replaceState: true });
		} catch {
			toast.show({ text: m.waiting_store_failed(), ms: 12_000 });
		}
		leaving = false;
	}

	async function lost() {
		await closeForm();
		found = null;
		void reloadEntries();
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
		const here = () => found?.entry.id === stop.id;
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
			void reloadEntries();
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
		const { vehicle: on, entry } = found;
		addEventListener('popstate', () => setTimeout(() => void remove(on, entry, onGap)), {
			once: true
		});
		closeGap();
	}

	async function remove(on: string, entry: Entry, onGap: 'ask' | 'just_delete' | NextStop) {
		if (deleting) return;
		deleting = true;
		message = '';
		try {
			await removeEntry(on, entry, onGap);
		} catch (caught) {
			const problem = failureOf(caught);
			if (problem.kind === 'problem' && problem.nextStop) {
				// Left meanwhile: the stop is still there, and there is no page to ask on.
				if (id !== entry.id) return;
				gap = { stop: entry.id, next: problem.nextStop, again: onGap !== 'ask' };
				pushState('', { ...page.state, deleteStop: true });
				return;
			}
			const target = redirectFor(problem);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			if (onlyReads(problem)) {
				// The page is drawn anew without the buttons, and says why.
				const code = problem.kind === 'problem' ? problem.code : '';
				if (code === 'forbidden')
					message = isCost(entry) ? m.cost_edit_no_access() : m.detail_no_access();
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
			offerUndo(on, entry);
		} finally {
			deleting = false;
		}
		// In place of the page, which has nothing to show any more.
		if (desktop.current) {
			closeEntry();
			// The table was there all the time, with the totals and the consumption from before.
			void stopHistory.refresh();
		} else if (origin() === '/history') history.back();
		else await goto(resolve('/history'), { replaceState: true });
	}

	// ---- The desktop: the stop in the sheet beside the table ----

	let sheet = $state<Sheet>();
	/** Where the content stands: in the page, or in the sheet. */
	let place = $state<HTMLElement>();

	const list = $derived(rows.entries ?? []);
	const at = $derived(list.findIndex((entry) => entry.id === id));
	const shown = $derived(
		waiting ? (list[at] ?? null) : found && vehicle && found.entry.id === id ? found.entry : null
	);
	const title = $derived.by(() => {
		if (!cost) return editing ? m.detail_edit_title() : m.detail_title();
		if (editing) return m.cost_edit_title();
		return shown && isCost(shown) ? costTitle(shown) : m.nav_costs();
	});
	const note = $derived.by(() => {
		if (!shown) return undefined;
		const name = vehicle?.name ?? waiting?.vehicle_name;
		if (editing) return [formatDay(shown.local_date), name].filter(Boolean).join(' · ');
		const other = vehicle !== null && vehicle.id !== stopHistory.vehicle;
		// Only the day of a cost was typed.
		const moment = isCost(shown) ? formatDate(shown.local_date) : formatMoment(shown.occurred_at);
		return other ? `${moment} · ${name}` : moment;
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
		const place = () => list.findIndex((entry) => entry.id === openId());
		const from = place();
		if (from === -1) return;
		let next = list[from + by];
		if (!next && by === 1 && stopHistory.next !== null) {
			await stopHistory.more();
			next = list[place() + 1];
			// The end of the table, which says it too, is mostly not on the screen.
			if (!next && stopHistory.older)
				toast.show({ text: failureMessage(stopHistory.older), ms: 12_000 });
		}
		if (!next) return;
		stepped = true;
		openEntry(next);
	}
</script>

{#snippet discardQuestion()}
	<Sheet
		open={page.state.stop === 'discard'}
		title={m.detail_discard_title()}
		closeLabel={m.action_close()}
		onclose={stay}
	>
		<p>{cost ? m.cost_discard_edit() : m.detail_discard_text()}</p>
		<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
		<Button variant="tinted" onclick={stay}>{m.stop_discard_stay()}</Button>
	</Sheet>
{/snippet}

{#snippet arrows()}
	{#if !editing}
		<span class="arrows">
			<button
				type="button"
				aria-label={m.detail_newer(nouns(stopHistory.mixed))}
				aria-disabled={at <= 0}
				onclick={() => step(-1)}
			>
				<Icon name="up" size={20} weight={2.4} />
			</button>
			<button
				type="button"
				aria-label={m.detail_older(nouns(stopHistory.mixed))}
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
					<InfoCard
						icon={cost ? 'coin' : 'fuel'}
						title={cost ? m.cost_gone_card() : m.detail_gone_card()}
						text={cost ? m.cost_gone_text() : m.detail_gone_text()}
					/>
					<Button size="large" href={resolve('/history')}>{m.detail_gone_action()}</Button>
				</div>
			{:else if found && isCost(found.entry) && vehicle && editing}
				<CostEditor
					bind:this={editor}
					cost={found.entry}
					{vehicle}
					onsaved={(entry: Cost) => saved(entry)}
					onstale={keep}
					ongone={lost}
					onleave={() => (closing = true)}
					oncancel={desktop.current ? back : undefined}
				/>
			{:else if found && isStop(found.entry) && vehicle && editing}
				<StopEditor
					bind:this={editor}
					stop={found.entry}
					{vehicle}
					onsaved={saved}
					onstale={keep}
					ongone={lost}
					onleave={() => (closing = true)}
					oncancel={desktop.current ? back : undefined}
				/>
			{:else if found && vehicle}
				{#if isCost(found.entry)}
					<CostDetails cost={found.entry} {vehicle} />
				{:else}
					<StopDetails
						stop={found.entry}
						{vehicle}
						stationHref={vehicle.id === activeVehicle(vehicles, data.me?.default_vehicle_id)?.id
							? resolve('/history') + stationQuery(found.entry.id)
							: undefined}
						busy={marking}
						onmark={writable
							? () => {
									if (found && isStop(found.entry)) void mark(found.vehicle, found.entry, true);
								}
							: undefined}
					/>
				{/if}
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
								if (found) void remove(found.vehicle, found.entry, 'ask');
							}}
						>
							{m.detail_delete()}
						</Button>
					</div>
				{:else}
					<p class="quiet">{isArchived(vehicle) ? m.detail_archived() : m.detail_read_only()}</p>
				{/if}
			{:else if !failure}
				<p class="quiet" role="status">{cost ? m.cost_loading() : m.detail_loading()}</p>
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
