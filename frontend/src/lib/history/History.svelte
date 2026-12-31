<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { afterNavigate, goto, invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import {
		api,
		failureOf,
		redirectFor,
		type HistoryKind,
		type Me,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import {
		Button,
		desktop,
		EmptyState,
		Icon,
		InfoCard,
		MonthHeader,
		Notice,
		SegmentedControl,
		StatusPill,
		StopRow,
		TopBar
	} from '#lib/ui/index.ts';
	import NoVehicle from '#lib/vehicles/NoVehicle.svelte';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import {
		activeVehicle,
		activeVehicles,
		canLog,
		isArchived,
		noStopText
	} from '#lib/vehicles/vehicles.ts';
	import LookingStrip from '#lib/vehicles/LookingStrip.svelte';
	import VehicleSwitcher from '#lib/vehicles/VehicleSwitcher.svelte';
	import {
		costsCsvPath,
		csvPath,
		fetchExport,
		fetchSelection,
		SELECTION_MAX
	} from '#lib/export/download.ts';
	import { saveFile } from '#lib/export/save.ts';
	import { leaveThen } from '#lib/leave.ts';
	import { comeIn, Gaps, goOut } from '#lib/motion/index.ts';
	import { unreachable } from '#lib/offline/cache.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { batch } from './batch.svelte.ts';
	import { categoryIcon } from '#lib/costs/categories.ts';
	import { costTitle } from '#lib/costs/answers.ts';
	import ColumnSheet from './ColumnSheet.svelte';
	import { chosenWith, keepsColumns, type ColumnId, type Widths } from './columns.ts';
	import CsvSheet from './CsvSheet.svelte';
	import { countOf, fromRef, isCost, nouns, type Entry } from './entry.ts';
	import { filterOf, NO_FILTER } from './filter.ts';
	import { stopHistory } from './history.svelte.ts';
	import HistoryTools from './HistoryTools.svelte';
	import { historyKinds } from './kind.ts';
	import { chooseFilter, entryHref, openEntry } from './open.ts';
	import { rows } from './rows.svelte.ts';
	import { dayText } from './report.ts';
	import RemoveEntry from './RemoveEntry.svelte';
	import SelectAll from './SelectAll.svelte';
	import SelectBox from './SelectBox.svelte';
	import { loadMatching, selection } from './selection.svelte.ts';
	import SelectionBar from './SelectionBar.svelte';
	import SelectionSheets from './SelectionSheets.svelte';
	import {
		byMonth,
		formatDay,
		formatExact,
		formatLitres,
		formatMonth,
		fuelLine,
		paidOf
	} from './stops.ts';
	import StopTable from './StopTable.svelte';
	import { readWidths, writeWidths } from './widths.ts';

	/**
	 * The history: cards by month on the phone, a table on the desktop. There it stays on the screen while an entry is open
	 * beside it, so the layout of these pages draws it, not the page.
	 */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		offline: boolean;
	}

	let { me, vehicles, offline }: Props = $props();

	const vehicle = $derived(activeVehicle(vehicles, me.default_vehicle_id));
	const vehicleId = $derived(vehicle?.id);
	const account = $derived(me.id);
	// Rows of the vehicle shown before are never under the name of this one.
	const entries = $derived(stopHistory.vehicle === vehicleId ? rows.entries : null);
	const months = $derived(byMonth(entries ?? [], stopHistory.months));
	const openId = $derived(page.params.id === undefined ? null : fromRef(page.params.id).id);
	/** The words for what is listed. */
	const words = $derived(nouns(stopHistory.mixed));

	// On the phone the entries close the gap of one that goes. The table keeps its place.
	let list = $state<HTMLElement>();
	const gaps = new Gaps();
	$effect.pre(() => {
		void months;
		untrack(() => gaps.before(list, 'li'));
	});
	$effect(() => {
		void months;
		untrack(() => gaps.after(list, 'li'));
	});

	// The notice above the list comes and goes, often while nobody looks: what is on the screen stays where it is. Browsers do
	// that by themselves (then nothing is left to correct), but not every one and not always.
	let summary = $state<HTMLElement>();
	const top = () => untrack(() => (list ?? summary)?.getBoundingClientRect().top);
	let stood: number | undefined;
	$effect.pre(() => {
		void [stopHistory.failure, stopHistory.filtered];
		stood = top();
	});
	$effect(() => {
		void [stopHistory.failure, stopHistory.filtered];
		const stands = top();
		if (stood === undefined || stands === undefined || window.scrollY <= 0) return;
		window.scrollBy(0, stands - stood);
	});

	const kindNames: Record<HistoryKind, () => string> = {
		all: m.history_kind_all,
		fuel: m.history_kind_fuel,
		costs: m.nav_costs
	};

	let table = $state<StopTable>();
	/** Where the open entry stands in the list: when it is deleted, the focus goes to the one that takes its place. */
	let at = 0;
	$effect(() => {
		const now = entries?.findIndex((entry) => entry.id === openId) ?? -1;
		if (now !== -1) at = now;
	});

	stopHistory.ask(filterOf(page.url.searchParams));
	$effect(() => {
		const [user, id] = [account, vehicleId];
		if (id !== undefined) untrack(() => void stopHistory.open(user, id));
	});

	afterNavigate(({ from, to, type, shallow }) => {
		if (shallow || !to) return;
		const beside = from?.route.id === '/history/[id]';
		// The page's own changes of the address have changed the filter already.
		if (type !== 'goto') void stopHistory.choose(filterOf(to.url.searchParams));
		// Coming back finds the list as it was left; opened anew it starts with one page.
		if (type !== 'popstate' && type !== 'goto' && !beside && to.route.id === '/history')
			stopHistory.shorten();
		// The sheet is closed. Whoever has gone on elsewhere on the page keeps the focus there.
		if (desktop.current && beside && to.route.id === '/history') {
			if (lost()) table?.focusRow(fromRef(from?.params?.id ?? '').id, at);
		}
	});

	$effect(() => {
		const failure = stopHistory.failure ?? stopHistory.older;
		const target = failure && redirectFor(failure);
		if (target) void goto(resolve(target), { invalidateAll: true });
		// Deleted, or no longer shared: ask which vehicles there are now.
		if (failure?.kind === 'problem' && failure.status === 404) void refreshAll();
	});

	onPullRefresh(() => stopHistory.refresh());

	/** The rest of the app may have noticed the missing connection too. */
	function retry() {
		void stopHistory.refresh();
		if (offline) void refreshAll();
	}

	/** Loads the next page shortly before its place scrolls into view. After a failure only the button does. */
	function whenNear(element: HTMLElement) {
		if (stopHistory.loading || stopHistory.failure || stopHistory.older) return;
		const observer = new IntersectionObserver(
			(entries) => {
				if (entries.some((entry) => entry.isIntersecting)) void stopHistory.more();
			},
			{ rootMargin: '0px 0px 600px' }
		);
		observer.observe(element);
		return () => observer.disconnect();
	}

	/** How many entries match, and what they add up to. */
	const found = $derived.by(() => {
		const { active, filtered, matching } = stopHistory;
		if (!active || !filtered || matching === null) return '';
		const found = countOf(matching);
		if (found === 0) return m.history_none(words);
		const paid = `${formatExact(matching.total)} ${matching.currency}`;
		if (matching.cost_count > 0)
			return found === 1
				? m.history_found_entry({ paid })
				: m.history_found_entries({ count: String(found), paid });
		const sums = { litres: formatLitres(matching.volume_l), paid };
		return found === 1
			? m.history_found_one(sums)
			: m.history_found({ count: String(matching.stop_count), ...sums });
	});
	const what = $derived.by(() => {
		const { year, text, station } = stopHistory.filter;
		return [
			station !== null && (stopHistory.station ?? m.stop_station()),
			year,
			text && m.history_quoted({ text })
		]
			.filter(Boolean)
			.join(', ');
	});
	const atStation = $derived(stopHistory.filter.station !== null);

	// A station is one of a vehicle: with another vehicle its whole history is there.
	let shownVehicle = untrack(() => vehicleId);
	/** The address still names it: the sheet in which the vehicle was chosen is a step on top of the page. */
	let addressLate = $state(false);
	$effect(() => {
		const before = shownVehicle;
		shownVehicle = vehicleId;
		if (before === undefined || vehicleId === undefined || before === vehicleId) return;
		untrack(() => {
			if (!atStation) return;
			void stopHistory.choose({ ...stopHistory.filter, station: null });
			addressLate = true;
		});
	});
	$effect(() => {
		if (!addressLate || Object.keys(page.state).length > 0) return;
		addressLate = false;
		untrack(() => chooseFilter(stopHistory.filter));
	});

	const controls = $derived(
		vehicle !== null && (stopHistory.active || (entries !== null && entries.length > 0))
	);

	// ---- Several entries at once: ticked in the table or, on the phone, in a mode of its own; with the bar at the bottom ----

	/** Nothing answers, so a selection could not be used. */
	const cut = $derived(
		offline ||
			[stopHistory.failure, stopHistory.older].some((each) => each !== null && unreachable(each))
	);
	const tickable = $derived(!cut && batch.running === null);
	/** What only waits on this device cannot be changed or exported on the server. */
	const loaded = $derived((entries ?? []).filter((entry) => rows.waitingOf(entry) === null));
	const ticked = $derived(loaded.filter(({ id }) => selection.has(id)).length);
	/** The phone: a tap on an entry ticks it. A step in the browser's history, so "Back" ends it. */
	const selecting = $derived(!desktop.current && page.state.selecting === true);
	const bar = $derived(
		vehicle !== null &&
			entries !== null &&
			(desktop.current ? selection.size > 0 : page.state.selecting === true)
	);
	let sheets = $state<SelectionSheets>();

	function tick(entry: Entry, range: boolean) {
		if (tickable && loaded.includes(entry)) selection.toggle(loaded, entry, range);
	}

	let startButton = $state<HTMLButtonElement>();
	let allButton = $state<HTMLButtonElement>();
	let barBox = $state<HTMLElement>();
	const lost = () => document.activeElement === null || document.activeElement === document.body;

	/** The mode was on when somebody last looked, and its step is being taken back: only once. */
	let wasOn = false;
	let starting = false;
	let ending: { gone: Promise<void>; resolve: () => void } | null = null;
	function startMode() {
		if (starting) return;
		starting = true;
		void pushState('', { ...page.state, selecting: true });
	}
	/** Settles once the step is gone. */
	function endMode(): Promise<void> {
		if (ending === null) {
			let resolve = () => {};
			const gone = new Promise<void>((done) => (resolve = done));
			ending = { gone, resolve };
			history.back();
		}
		return ending.gone;
	}

	// "Done", "Back" and an action that leaves nothing selected all end in the same place: the step is gone. A selection goes
	// along when the window crosses the line to the desktop, which has no such mode.
	$effect(() => {
		const [phone, on, some] = [!desktop.current, page.state.selecting === true, selection.size > 0];
		const covered = Object.keys(page.state).length > (on ? 1 : 0);
		untrack(() => {
			const before = wasOn;
			wasOn = phone && on;
			if (on) starting = false;
			else {
				ending?.resolve();
				ending = null;
			}
			if (phone && before && !on) {
				selection.clear();
				if (lost()) startButton?.focus();
			} else if (wasOn && !before) {
				if (lost()) allButton?.focus();
			} else if (!covered && phone && !on && some) startMode();
			else if (!covered && !phone && on) void endMode();
		});
	});
	onDestroy(() => {
		ending?.resolve();
		if (wasOn) selection.clear();
	});

	// In place of the tab bar it comes and goes with a movement. Going: before it is taken out of the page.
	$effect.pre(() => {
		if (!bar && barBox && !desktop.current) goOut(barBox, 'selection');
	});
	$effect(() => {
		if (selecting && barBox) comeIn(barBox, 'selection');
	});

	function endSelection() {
		if (selecting) return void endMode();
		// The buttons go with the bar; whoever has the focus elsewhere keeps it.
		const inBar = document.activeElement?.closest('[role="toolbar"]') != null;
		selection.clear();
		if (inBar) table?.focusActive();
	}

	$effect(() => {
		batch.home = () =>
			desktop.current ? table?.focusActive() : (allButton ?? startButton)?.focus();
		batch.ended = async () => {
			if (selecting) await endMode();
		};
		return () => (batch.home = batch.ended = null);
	});

	function escape(event: KeyboardEvent) {
		if (event.key !== 'Escape' || event.defaultPrevented || !bar || batch.running !== null) return;
		// A sheet closes first.
		if (document.querySelector('dialog[open]')) return;
		event.preventDefault();
		endSelection();
	}

	/** The open entry is one of them: what is typed in its form would be lost, so the form asks first. */
	function before(next: () => void) {
		if (openId !== null && selection.has(openId)) leaveThen(next);
		else next();
	}

	/** A finger rests on an entry: the mode starts with it ticked. */
	function hold(entry: Entry) {
		if (cut) toast.show({ text: m.select_offline() });
		else if (tickable && loaded.includes(entry) && !selection.has(entry.id)) {
			selection.toggle(loaded, entry, false);
			startMode();
		}
	}

	// ---- The phone: an entry swiped to the left uncovers "Delete" ----

	let removal = $state<RemoveEntry>();
	/** The texts of a row. The icon tells the two kinds apart, so it is there only where both can be. */
	function rowOf(entry: Entry) {
		if (isCost(entry))
			return {
				icon: categoryIcon(entry.category),
				amount: entry.amount ? formatExact(entry.amount) : '',
				currency: entry.amount ? (entry.currency ?? '') : m.cost_no_amount(),
				detail: [entry.title, entry.vendor, entry.automatic && m.cost_automatic()]
					.filter(Boolean)
					.join(' · ')
			};
		return {
			icon: stopHistory.mixed ? ('fuel' as const) : undefined,
			...paidOf(entry),
			detail: fuelLine(entry)
		};
	}

	/** What waits to be sent has no way to be deleted, on its page neither; what was refused has. */
	function swipeOf(entry: Entry) {
		const waiting = rows.waitingOf(entry)?.entry;
		if (vehicle === null || !canLog(vehicle) || (waiting && waiting.state !== 'refused')) return;
		return {
			label: m.select_remove(),
			enabled: () => batch.running === null && removal?.busy() === false,
			run: () => removal?.remove(entry)
		};
	}

	// ---- The table's columns: which ones is saved in the account, how wide they are on this device ----

	let columnSheet = $state<ColumnSheet>();
	let columnMessage = $state('');
	/** Chosen here and on its way. */
	let columnsAhead = $state.raw<{ to: ColumnId[] | null } | null>(null);
	const chosen = $derived(columnsAhead ? columnsAhead.to : (me.history_columns ?? null));
	let widths = $state.raw<Widths>(readWidths());

	// One after the other, so the last choice is the one that stays.
	let saving = Promise.resolve();
	let columnsWaiting = $state(0);
	function saveColumns(to: ColumnId[] | null) {
		const own = { to };
		columnsAhead = own;
		columnMessage = '';
		columnsWaiting += 1;
		saving = saving.then(async () => {
			try {
				// A later choice is waiting, and has this one in it.
				if (columnsAhead !== own) return;
				await api.setHistoryColumns(to);
				// The next one is not kept waiting.
				if (columnsAhead !== own) return;
				await refreshAll();
				// The sheet closed meanwhile may have cut that short: then the page still has the old account, and what was saved goes on
				// counting until it has the new one (the effect below).
			} catch (caught) {
				const failure = failureOf(caught);
				const target = redirectFor(failure);
				if (target) await goto(resolve(target), { invalidateAll: true });
				else columnMessage = failureMessage(failure);
				if (columnsAhead === own) columnsAhead = null;
			} finally {
				columnsWaiting -= 1;
			}
		});
	}
	$effect(() => {
		if (
			columnsAhead &&
			columnsWaiting === 0 &&
			String(me.history_columns) === String(columnsAhead.to)
		)
			columnsAhead = null;
	});

	function setWidths(next: Widths, done: boolean) {
		widths = next;
		if (done) writeWidths(next);
	}

	// ---- Files: fuel stops and costs are one each, so where both are meant the person says which ----

	let csv = $state<CsvSheet>();

	function exportSelected() {
		const costs = selection.entries.filter(isCost).length;
		if (costs > 0 && costs < selection.size) csv?.ask('selected');
		else saveSelected(costs > 0);
	}
	function saveSelected(costs: boolean) {
		if (vehicleId === undefined) return;
		const id = vehicleId;
		const ids = selection.entries
			.filter((entry) => isCost(entry) === costs)
			.map((entry) => entry.id);
		void saveFile(
			() => fetchSelection(id, ids, 'gefuel-vehicle.csv', () => {}, fetch, costs),
			costs
		);
	}

	function exportMatching() {
		if (stopHistory.kind === 'all' && stopHistory.hasCosts) csv?.ask('matching');
		else saveMatching(stopHistory.kind === 'costs');
	}
	/** Everything the filter leaves; without one the whole vehicle, which has no upper limit. */
	function saveMatching(costs: boolean) {
		if (vehicleId === undefined) return;
		const [id, { filter, active }] = [vehicleId, stopHistory];
		void saveFile(async () => {
			const path = costs ? costsCsvPath(id) : csvPath(id);
			if (!active)
				return { file: await fetchExport(path, 'gefuel-vehicle.csv', () => {}), missing: 0 };
			const ids: string[] = [];
			let many = false;
			await loadMatching(id, costs ? 'costs' : 'fuel', filter, null, (found, total) => {
				ids.push(...found.map((entry) => entry.id));
				many = total > SELECTION_MAX;
				return !many;
			});
			if (many)
				toast.show({
					text: m.select_too_many({ max: String(SELECTION_MAX), ...nouns(costs) }),
					ms: 12_000
				});
			else if (ids.length === 0) toast.show({ text: m.history_none(nouns(costs)) });
			if (many || ids.length === 0) return null;
			return fetchSelection(id, ids, 'gefuel-vehicle.csv', () => {}, fetch, costs);
		}, costs);
	}
</script>

{#snippet lead(entry: Entry | null)}
	{#if entry === null}
		<SelectBox
			label={m.select_loaded(words)}
			checked={ticked > 0 && ticked === loaded.length}
			some={selection.size > 0 && ticked < loaded.length}
			disabled={!tickable || loaded.length === 0}
			reason={cut ? m.select_offline() : undefined}
			onselect={() => selection.toggleLoaded(loaded)}
		/>
	{:else}
		{@render box(entry)}
	{/if}
{/snippet}

{#snippet everything()}
	{#if vehicleId !== undefined && ticked > 0 && ticked === loaded.length}
		<SelectAll {vehicleId} disabled={!tickable} />
	{/if}
{/snippet}

{#snippet badge()}
	<!-- The strip below the title says it of the archive. -->
	{#if vehicle !== null && !canLog(vehicle) && !isArchived(vehicle)}
		<StatusPill kind="partial">
			<span class="badge">
				<Icon name="lock" size={14} weight={2.4} />
				{m.vehicle_role_read_only()}
			</span>
		</StatusPill>
	{/if}
{/snippet}

{#snippet stale()}
	{#if !stopHistory.filtered}
		<Notice tone="info">
			{stopHistory.active ? m.history_filter_offline() : m.history_costs_offline()}
		</Notice>
	{:else if stopHistory.failure}
		<Notice tone={offline ? 'info' : 'error'}>
			{m.history_stale({ reason: failureMessage(stopHistory.failure) })}
		</Notice>
	{/if}
	{#if stopHistory.failure}
		<div class="actions">
			<Button variant="tinted" onclick={retry}>{m.action_retry()}</Button>
		</div>
	{/if}
{/snippet}

{#snippet noFilter()}
	<Button variant="tinted" onclick={() => chooseFilter(NO_FILTER)}>
		{m.history_show_all(words)}
	</Button>
{/snippet}

{#snippet box(entry: Entry)}
	{#if rows.waitingOf(entry) === null}
		<SelectBox
			label={m.select_stop({
				stop: [dayText(entry), isCost(entry) ? costTitle(entry) : entry.station_name]
					.filter(Boolean)
					.join(', ')
			})}
			checked={selection.has(entry.id)}
			disabled={!tickable}
			reason={cut ? m.select_offline() : undefined}
			inRow={desktop.current}
			row={!desktop.current}
			onselect={(range) => tick(entry, range)}
		/>
	{/if}
{/snippet}

{#snippet switcher()}
	<VehicleSwitcher {vehicles} defaultId={me.default_vehicle_id} />
{/snippet}

{#snippet every()}
	<button
		type="button"
		class="chip"
		aria-disabled={!tickable || loaded.length === 0}
		bind:this={allButton}
		onclick={() => {
			if (tickable) selection.toggleLoaded(loaded);
		}}
	>
		{ticked > 0 && ticked === loaded.length ? m.select_none() : m.select_every()}
	</button>
{/snippet}

{#snippet finish()}
	<button type="button" class="chip strong" onclick={() => void endMode()}>
		{m.select_finish()}
	</button>
{/snippet}

{#snippet start()}
	<button
		type="button"
		class="chip"
		aria-disabled={cut}
		aria-describedby={cut ? 'select-offline' : undefined}
		bind:this={startButton}
		onclick={() => {
			if (!cut) startMode();
		}}
	>
		{m.select_start()}
	</button>
	{#if cut}<p class="why" id="select-offline">{m.select_offline()}</p>{/if}
{/snippet}

{#snippet tools()}{#if controls}<HistoryTools
			oncsv={exportMatching}
			oncolumns={keepsColumns(me) ? () => columnSheet?.show() : undefined}
		/>{/if}{/snippet}

<svelte:window onkeydown={escape} />
<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') void stopHistory.refresh();
	}}
/>

<main class={['page wide', { bar }]}>
	<TopBar
		title={m.nav_history()}
		action={tools}
		{badge}
		leading={selecting ? every : switcher}
		trailing={selecting ? finish : undefined}
		aside={!selecting && vehicle !== null && loaded.length > 0 ? start : undefined}
	/>

	<LookingStrip {vehicle} />
	{#if vehicles === null}
		<Notice>{m.vehicles_load_failed()}</Notice>
		<div class="actions">
			<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
		</div>
	{:else if vehicle === null && activeVehicles(vehicles).length === 0}
		<NoVehicle {vehicles} />
	{:else if vehicle === null}
		<EmptyState title={m.home_choose_title()} text={m.home_choose_text()}>
			{#snippet action()}
				<Button
					variant="light"
					size="large"
					onclick={(event) => vehicleSheet.show(event.currentTarget)}
				>
					{m.vehicle_choose()}
				</Button>
			{/snippet}
		</EmptyState>
	{:else if entries === null}
		{#if stopHistory.failure}
			<Notice>{failureMessage(stopHistory.failure)}</Notice>
			<div class="actions">
				<Button onclick={() => stopHistory.refresh()}>{m.action_retry()}</Button>
			</div>
		{:else}
			<p class="quiet" role="status">{m.history_loading(words)}</p>
		{/if}
	{:else}
		{@render stale()}
		{#if stopHistory.hasCosts && !selecting && !atStation}
			<div class="kinds">
				<SegmentedControl
					label={m.history_kind()}
					quiet
					options={historyKinds.map((kind) => ({ value: kind, label: kindNames[kind]() }))}
					bind:value={() => stopHistory.kind, (kind) => void stopHistory.show(kind as HistoryKind)}
				/>
			</div>
		{/if}
		<p
			class={['found', { some: found !== '', 'visually-hidden': entries.length === 0 }]}
			role="status"
			bind:this={summary}
		>
			{found}
		</p>
		{#if stopHistory.active && (!desktop.current || atStation)}
			<!-- The phone has no fields for the filter, and no window has one for the station. -->
			<div class="filter">
				<span>{m.history_filtered({ what })}</span>
				{#if !selecting}{@render noFilter()}{/if}
			</div>
		{/if}
		{#if entries.length === 0 && stopHistory.active}
			<InfoCard
				icon="search"
				title={m.history_none(words)}
				text={atStation
					? m.history_none_station()
					: stopHistory.mixed
						? m.history_none_entry_text({ what })
						: m.history_none_text({ what })}
			/>
			{#if desktop.current && !atStation}<div class="actions">{@render noFilter()}</div>{/if}
		{:else if entries.length === 0 && canLog(vehicle)}
			<EmptyState
				title={m.home_first_stop_title()}
				text={m.history_empty_text({ vehicle: vehicle.name })}
			>
				{#snippet action()}
					<Button variant="light" size="large" href={resolve('/add')}>
						<Icon name="plus" size={20} weight={2.6} />
						{m.nav_add()}
					</Button>
					<Button variant="ghost" size="large" href={resolve('/settings/import')}>
						{m.import_from_table()}
					</Button>
				{/snippet}
			</EmptyState>
		{:else if entries.length === 0}
			<EmptyState title={m.home_first_stop_title()} text={noStopText(vehicle)} />
		{:else if desktop.current}
			<StopTable
				bind:this={table}
				{months}
				currency={vehicle.currency}
				caption={m.history_caption({ vehicle: vehicle.name, ...words })}
				{openId}
				busy={stopHistory.loading}
				kind={stopHistory.filtered ? stopHistory.kind : 'fuel'}
				hasCosts={stopHistory.hasCosts}
				choice={chosen}
				{widths}
				onwidths={setWidths}
				href={entryHref}
				onopen={openEntry}
				onend={() => void stopHistory.more()}
				{lead}
				selected={(id) => selection.has(id)}
				onselect={tick}
				top={everything}
				note={cut ? m.select_offline() : undefined}
			/>
		{:else}
			{#if selecting}<div class="everything">{@render everything()}</div>{/if}
			<div bind:this={list}>
				{#each months as { month, entries: inMonth, head } (month)}
					<MonthHeader
						title={formatMonth(month)}
						count={head?.count}
						total={head ? `${vehicle.currency} ${head.total}` : undefined}
						split={head?.split}
					/>
					<ul class="card">
						{#each inMonth as entry (entry.id)}
							<StopRow
								href={selecting ? null : entryHref(entry)}
								{...rowOf(entry)}
								date={formatDay(entry.local_date)}
								status={rows.statusOf(entry)}
								onhold={rows.waitingOf(entry) === null ? () => hold(entry) : undefined}
								swipe={selecting ? undefined : swipeOf(entry)}
							>
								{#snippet lead()}{@render box(entry)}{/snippet}
							</StopRow>
						{/each}
					</ul>
				{/each}
			</div>
		{/if}
		{#if entries.length > 0 && stopHistory.next !== null}
			{#if stopHistory.older}<Notice>{failureMessage(stopHistory.older)}</Notice>{/if}
			<div class="more" {@attach whenNear}>
				<Button variant="tinted" onclick={() => stopHistory.more()}>
					{stopHistory.loading ? m.history_loading(words) : m.history_more()}
				</Button>
			</div>
		{/if}
	{/if}
	{#if bar && vehicle !== null}
		<SelectionBar
			currency={vehicle.currency}
			writable={canLog(vehicle)}
			archived={isArchived(vehicle)}
			offline={cut}
			onstation={() => before(() => sheets?.chooseStation())}
			oncsv={exportSelected}
			ondelete={() => before(() => void batch.delete(vehicle.id, selection.entries))}
			onend={endSelection}
			bind:box={barBox}
		/>
	{/if}
	{#if vehicle !== null}
		<p class="visually-hidden" role="status">
			{#if selection.size > 0}{m.select_count({ count: String(selection.size) })}
			{:else if selecting && !cut}{m.select_tap(words)}{/if}
		</p>
	{/if}
</main>
{#if keepsColumns(me) && desktop.current}
	<ColumnSheet
		bind:this={columnSheet}
		choice={chosen}
		message={columnMessage}
		onchoose={(key, on) => saveColumns(chosenWith(chosen, key, on))}
		onreset={() => {
			setWidths({}, true);
			if (chosen !== null) saveColumns(null);
		}}
	/>
{/if}
{#if vehicleId !== undefined}
	<SelectionSheets bind:this={sheets} {vehicleId} />
	<CsvSheet
		bind:this={csv}
		onchoose={(what, costs) => (what === 'selected' ? saveSelected(costs) : saveMatching(costs))}
	/>
	{#if !desktop.current}<RemoveEntry bind:this={removal} {vehicleId} />{/if}
{/if}

<style>
	.bar {
		padding-bottom: calc(2.5rem + var(--bar-room, 0px));
	}
	.badge {
		display: flex;
		align-items: center;
		gap: 0.3125rem;
	}
	.chip {
		min-width: var(--tap);
		min-height: var(--tap);
		padding: 0.25rem min(var(--space-4), 4vw);
		border: 0;
		border-radius: min(var(--radius-pill), 1.75rem);
		background: var(--tint);
		color: var(--accent-text);
		/* Two of them stand beside each other on the narrowest phone, also with very large text. */
		font-size: min(1rem, 7vw);
		line-height: 1.2;
		font-weight: 700;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	.strong {
		flex: none;
		background: linear-gradient(180deg, var(--action-from), var(--action-to));
		color: var(--on-accent);
	}
	.chip:active {
		opacity: 0.7;
	}
	.chip[aria-disabled='true'] {
		opacity: 0.5;
		cursor: not-allowed;
	}
	.why {
		flex: 1 0 100%;
		color: var(--text-secondary);
		font-size: var(--text-callout);
	}
	/* Below the top bar wherever the list stands, or nobody would see the offer after "Select all". With very large text it
	   would cover the list: there the second value is far below zero, and it stays at the top of the list. */
	.everything {
		position: sticky;
		top: min(calc(var(--safe-top) + 4rem), calc((100vw - 18rem) * 999));
		z-index: 5;
		border-radius: var(--radius-field);
		background: var(--bg);
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	.more {
		display: flex;
		justify-content: center;
		margin-top: var(--space-4);
	}
	.quiet {
		color: var(--text-secondary);
	}
	.kinds {
		max-width: 26rem;
		margin-bottom: var(--space-2);
	}
	/* Side by side on the narrowest phone, too; only very large text puts them below each other. */
	.kinds :global(label) {
		flex: 1 1 auto;
		min-width: var(--tap);
	}
	.found.some {
		margin-bottom: var(--space-3);
		padding-inline: var(--space-1);
		color: var(--text-secondary);
		font-size: var(--text-callout);
		font-variant-numeric: tabular-nums;
	}
	.filter {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2) var(--space-3);
		margin-bottom: var(--space-3);
		overflow-wrap: anywhere;
	}
	main > :global(.actions) {
		margin-bottom: var(--space-4);
	}
</style>
