<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { beforeNavigate, goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		BATCH_MAX,
		failureOf,
		redirectFor,
		type FuelStop,
		type StoredImport
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { markBody } from '#lib/history/edit.ts';
	import { reloadEntries } from '#lib/history/remove.ts';
	import { readFile, ReadError } from '#lib/import/index.ts';
	import ColumnsStep from '#lib/import/ColumnsStep.svelte';
	import Earlier from '#lib/import/Earlier.svelte';
	import FileStep from '#lib/import/FileStep.svelte';
	import QuestionsStep from '#lib/import/QuestionsStep.svelte';
	import ResultStep from '#lib/import/ResultStep.svelte';
	import RowsStep from '#lib/import/RowsStep.svelte';
	import StepHead from '#lib/import/StepHead.svelte';
	import SummaryStep from '#lib/import/SummaryStep.svelte';
	import VehiclesStep from '#lib/import/VehiclesStep.svelte';
	import {
		applyFindings,
		columnGroups,
		fileProblem,
		hiddenFields,
		missingNeeds,
		needsLook,
		openFlow,
		openQuestions,
		openRows,
		requestOf,
		setKnown,
		stopsToMark,
		summaries,
		tooManySheets,
		tooManyStops,
		usedSheets,
		vehicleErrors,
		type Flow,
		type VehicleErrors
	} from '#lib/import/flow.ts';
	import { problemText, readErrorText } from '#lib/import/texts.ts';
	import { backTo } from '#lib/nav.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { placesOf, type FieldKey } from '#lib/stops/fields.ts';
	import { activeVehicles } from '#lib/vehicles/vehicles.ts';
	import { Button, desktop, Notice, Sheet, TopBar } from '#lib/ui/index.ts';

	/**
	 * Fuel stops from a spreadsheet, in five steps. Nothing is stored before the last button. Each step is an entry of the history, so
	 * "Back" and the back gesture go one step back; what was said lives only as long as this page.
	 */
	let { data } = $props();

	type Step = 'file' | 'vehicles' | 'columns' | 'questions' | 'rows' | 'summary';
	const numbers: Record<Step, number> = {
		file: 1,
		vehicles: 2,
		columns: 3,
		questions: 3,
		rows: 4,
		summary: 5
	};
	const titles: Record<Step, () => string> = {
		file: m.import_title,
		vehicles: m.vehicles_title,
		columns: m.import_step_columns,
		questions: m.import_step_questions,
		rows: m.import_step_rows,
		summary: m.import_step_summary
	};

	let flow = $state.raw<Flow | null>(null);
	let result = $state.raw<{
		stored: StoredImport;
		hidden: FieldKey[];
		unmarked: boolean;
	} | null>(null);

	// After a reload the history still has the steps, but the file is gone: it begins again.
	const place = $derived(flow ? page.state.import : undefined);
	const step = $derived((place?.step ?? 'file') as Step);
	const depth = $derived(place?.depth ?? 0);

	let reading = $state(false);
	let busy = $state<'check' | 'store' | null>(null);
	let message = $state('');
	/** What the server found: it stands above the rows it is about. */
	let news = $state('');
	/** Going on was refused: what is missing is marked from then on. */
	let tried = $state(false);
	let errors = $state.raw<Map<number, VehicleErrors>>(new Map());
	/** The desktop shows the open row beside the list, without a step in the history. */
	let selected = $state<string | null>(null);
	let earlier = $state<Earlier>();
	/** The answer to "store" was lost: it may be stored. */
	let uncertain = false;
	/** Counts what is on its way: after a step back its answer is not wanted any more. */
	let run = 0;

	const back = backTo('/more', { from: 'any' });
	const vehicles = $derived(activeVehicles(data.vehicles) ?? []);

	// ---- Steps ----

	const go = (next: Step, row?: string) =>
		pushState('', {
			...page.state,
			import: { step: next, depth: depth + 1, ...(row !== undefined && { row }) }
		});

	/** Resolves when the browser is there. */
	const goBack = (steps: number) =>
		new Promise<void>((done) => {
			if (steps === 0) return done();
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.go(-steps);
		});

	// A new step begins at its title, for the eye and for a screen reader. Coming back from a row leads to that row.
	let before = { at: '', depth: 0, row: undefined as string | undefined };
	$effect(() => {
		const now = { at: `${step}:${result?.stored.id ?? ''}`, depth, row: place?.row };
		untrack(() => {
			const last = before;
			before = now;
			if (last.at === '' || (last.at === now.at && last.row === now.row)) return;
			if (last.at !== now.at) {
				message = news = '';
				tried = false;
				run += 1;
				busy = null;
			}
			void arrive(
				last.row !== undefined && now.row === undefined ? last.row : null,
				now.depth > last.depth
			);
		});
	});
	async function arrive(row: string | null, forward: boolean) {
		await tick();
		const entry = row && document.querySelector<HTMLElement>(`[data-row="${CSS.escape(row)}"]`);
		if (entry) return entry.focus();
		if (forward || result) window.scrollTo(0, 0);
		const title = document.querySelector<HTMLElement>('main h1');
		title?.setAttribute('tabindex', '-1');
		title?.focus({ preventScroll: true });
	}

	function openRow(key: string) {
		if (desktop.current) selected = key;
		else if (place?.row === undefined) void go('rows', key);
		else void nextRow(key);
	}
	/** The next row takes the place of the open one: "Back" leads to the list, not through all of them. */
	async function nextRow(key: string) {
		await goBack(1);
		await go('rows', key);
	}

	// ---- Leaving asks, as long as there is something to lose ----

	let asking = $state(false);
	let leaving = false;
	let onward: () => void = () => undefined;

	beforeNavigate((navigation) => {
		const { type, to, shallow, willUnload, cancel } = navigation;
		// The form for a new stop opens over the page, and nothing is lost.
		if (leaving || shallow || flow === null || to?.route.id === '/add') return;
		cancel();
		if (willUnload) return;
		// Back again, with the question open: that closes it, like every sheet.
		if (asking) {
			asking = false;
			return;
		}
		if (type === 'popstate') {
			const { delta } = navigation;
			onward = () => history.go(delta);
		} else if (to) {
			const { url } = to;
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- the address that was asked for
			onward = () => void goto(url);
		}
		asking = true;
	});
	function leave() {
		leaving = true;
		asking = false;
		onward();
	}

	/** The session is over, or something else that a page of its own is for. */
	async function elsewhere(caught: unknown): Promise<boolean> {
		const target = redirectFor(failureOf(caught));
		if (!target) return false;
		leaving = true;
		await goto(resolve(target), { invalidateAll: true });
		return true;
	}

	// ---- 1: the file ----

	async function pick(file: File) {
		reading = true;
		message = '';
		result = null;
		try {
			const tables = await readFile(file);
			const opened = openFlow(file.name, tables, {
				currency: data.me?.default_currency ?? data.me?.instance_currency ?? '',
				vehicles,
				now: new Date()
			});
			const problem = fileProblem(opened);
			if (problem) message = problemText(problem);
			else {
				flow = opened;
				errors = new Map();
				selected = null;
				uncertain = false;
				await go('vehicles');
			}
		} catch (caught) {
			const code = caught instanceof ReadError ? caught.code : 'failed';
			message = readErrorText(code, formatNumber(String(Math.ceil(file.size / 1024 / 1024))));
		} finally {
			reading = false;
		}
	}

	// ---- On to the next step ----

	const change = (next: Flow) => {
		flow = next;
		message = news = '';
		if (step === 'vehicles' && errors.size > 0) errors = vehicleErrors(next);
	};

	async function next() {
		if (!flow || busy) return;
		message = '';
		if (step === 'vehicles') {
			errors = vehicleErrors(flow);
			if (usedSheets(flow).length === 0) message = m.import_none_used();
			else if (tooManySheets(flow)) message = m.import_too_many_sheets();
			else if (errors.size > 0) {
				message = m.error_check_fields();
				await tick();
				document.querySelector<HTMLElement>('main [aria-invalid="true"]')?.focus();
			} else if (columnGroups(flow).length > 0) await go('columns');
			else await prepare();
		} else if (step === 'columns') {
			tried = true;
			const wrong = columnGroups(flow).filter(([sheet]) => missingNeeds(sheet).length > 0);
			if (wrong.length > 0) message = m.import_columns_missing();
			else if (columnGroups(flow).some(([sheet]) => openQuestions(sheet).length > 0)) {
				await go('questions');
			} else await prepare();
		} else if (step === 'questions') {
			tried = true;
			const open = columnGroups(flow).some(([sheet]) => openQuestions(sheet).length > 0);
			if (!open) await prepare();
		} else if (step === 'rows') await recheck();
		else if (step === 'summary') await store();
	}

	/** Every stop of a vehicle, and its stations. */
	async function known(vehicle: string) {
		const stops: FuelStop[] = [];
		let cursor: string | null = null;
		do {
			const part = await api.fuelStops(vehicle, cursor, {}, BATCH_MAX);
			stops.push(...part.stops);
			cursor = part.next_cursor ?? null;
		} while (cursor !== null);
		return { stops, stations: await api.stations(vehicle, '', 100) };
	}

	/** What the chosen vehicles have by now. */
	async function withKnown(current: Flow): Promise<Flow> {
		let loaded = current;
		for (const { key, target } of usedSheets(current)) {
			if (target) loaded = setKnown(loaded, key, await known(target.id));
		}
		return loaded;
	}

	/** Stops of these vehicles that wait on this device go first, or they would come a second time. */
	async function sendWaiting(current: Flow): Promise<string | null> {
		const waiting = () =>
			outbox.entries.filter(({ vehicle }) =>
				usedSheets(current).some(({ target }) => target?.id === vehicle)
			);
		await outbox.refresh();
		if (waiting().length === 0) return null;
		await outbox.sendNow();
		await outbox.refresh();
		const [left] = waiting();
		if (!left) return null;
		return left.state === 'refused'
			? m.import_waiting_refused({ vehicle: left.vehicle_name })
			: m.import_waiting({ vehicle: left.vehicle_name, count: String(waiting().length) });
	}

	/** Asks the server about everything that can be stored so far. Null: the person has to do something first. */
	async function check(current: Flow, mine: number): Promise<Flow | null> {
		if (tooManyStops(current)) {
			message = m.import_too_many();
			return null;
		}
		const request = requestOf(current, 'check');
		if (!request) return current;
		const answer = await api.importStops(request);
		if (mine !== run) return null;
		const { flow: checked, vehicles: wrong } = applyFindings(current, answer.vehicles);
		if (wrong.size === 0) return checked;
		await toVehicles(wrong);
		return null;
	}

	/** The server does not take a new vehicle as it is: back to its fields. */
	async function toVehicles(wrong: Map<number, VehicleErrors>) {
		await goBack(depth - 1);
		await tick();
		errors = wrong;
		message = m.error_check_fields();
	}

	/** Runs something with the server, one at a time, and says why it did not work. */
	async function withServer(kind: 'check' | 'store', action: (mine: number) => Promise<void>) {
		busy = kind;
		const mine = (run += 1);
		try {
			await action(mine);
		} catch (caught) {
			if (mine !== run || (await elsewhere(caught))) return;
			const failure = failureOf(caught);
			message =
				failure.kind === 'network'
					? uncertain
						? m.import_answer_lost()
						: m.import_offline()
					: failureMessage(failure);
		} finally {
			if (mine === run) busy = null;
		}
	}

	/** Before the rows are shown everything is known: what is on the vehicles, and what the server says. */
	const prepare = () =>
		withServer('check', async (mine) => {
			if (!flow) return;
			const waiting = await sendWaiting(flow);
			if (mine !== run) return;
			if (waiting) {
				message = waiting;
				return;
			}
			const loaded = await withKnown(flow);
			if (mine !== run) return;
			const checked = await check(loaded, mine);
			if (!checked || mine !== run) return;
			flow = checked;
			selected = null;
			await go(needsLook(checked) ? 'rows' : 'summary');
		});

	const recheck = () =>
		withServer('check', async (mine) => {
			if (!flow || openRows(flow) > 0) return;
			let checked = await check(flow, mine);
			if (!checked || mine !== run) return;
			if (checked.sheets.some(({ findings }) => findings.size > 0)) {
				// Somebody was faster: with the newest stops the rows say it themselves.
				checked = await withKnown(checked);
				if (mine !== run) return;
				flow = checked;
				await tell(m.import_found_more());
				return;
			}
			flow = checked;
			await go('summary');
		});

	// ---- 5: import ----

	const store = () =>
		withServer('store', async (mine) => {
			if (!flow) return;
			if (uncertain) {
				const stored = await api.storedImport(flow.importId).catch((caught) => {
					if (failureOf(caught).kind === 'network') throw caught;
					return null;
				});
				if (stored) return finish(stored);
				uncertain = false;
			}
			const request = requestOf(flow, 'store');
			if (!request) return;
			try {
				const { import: stored } = await api.importStops(request);
				if (stored) await finish(stored);
			} catch (caught) {
				const failure = failureOf(caught);
				if (failure.kind === 'network') uncertain = true;
				if (failure.kind !== 'problem' || !failure.findings) throw caught;
				await refused(failure.findings, mine);
			}
		});

	/** Nothing was stored: the rows that do not fit any more are looked at again. */
	async function refused(findings: Parameters<typeof applyFindings>[1], mine: number) {
		if (!flow) return;
		const { flow: checked, vehicles: wrong } = applyFindings(flow, findings);
		if (wrong.size > 0) {
			flow = checked;
			return toVehicles(wrong);
		}
		const loaded = await withKnown(checked);
		if (mine !== run) return;
		flow = loaded;
		await goBack(1);
		if (page.state.import?.step !== 'rows') await go('rows');
		await tick();
		await tell(m.import_refused());
	}

	async function tell(text: string) {
		news = text;
		await tick();
		window.scrollTo(0, 0);
	}

	async function finish(stored: StoredImport) {
		if (!flow) return;
		const marks = stopsToMark(flow);
		const hidden = hiddenFields(flow, placesOf(data.me));
		let unmarked = false;
		for (const { vehicle, stop } of marks) {
			const body = markBody(stop, vehicle.currency, true);
			if (!body) unmarked = true;
			else {
				await api.updateFuelStop(vehicle.id, stop.id, body).catch(() => (unmarked = true));
			}
		}
		const steps = depth;
		flow = null;
		uncertain = false;
		result = { stored, hidden, unmarked };
		await goBack(steps);
		await Promise.all([earlier?.load(), reloadEntries()]);
	}

	const total = $derived(
		flow && step === 'summary' ? summaries(flow).reduce((sum, { all }) => sum + all.stops, 0) : 0
	);
	const open = $derived(flow && step === 'rows' ? openRows(flow) : 0);
	const label = $derived(
		busy === 'check'
			? m.import_checking()
			: busy === 'store'
				? m.import_storing()
				: step === 'summary'
					? total === 1
						? m.import_store_one()
						: m.import_store({ count: String(total) })
					: open > 0
						? m.import_open({ count: String(open) })
						: m.action_continue()
	);
	/** On the desktop the list of "More" steps aside for the tables, as for an open sheet (app.css). */
	const roomy = $derived(numbers[step] >= 3);
	const detail = $derived(place?.row !== undefined && !desktop.current);
	const title = $derived(result && !flow ? m.import_title_done() : titles[step]());
</script>

{#if data.me}
	<main class={['page', { 'beside-sheet': roomy }]}>
		<TopBar
			{title}
			onback={() => (depth > 0 ? history.back() : back())}
			backLabel={detail ? m.import_step_rows() : m.action_back()}
			section
		/>
		{#if flow && step !== 'file'}<StepHead step={numbers[step]} file={flow.file.name} />{/if}

		{#if step === 'file' || !flow}
			{#if result}
				<ResultStep
					stored={result.stored}
					hidden={result.hidden}
					unmarked={result.unmarked}
					onundo={(button) => void earlier?.ask(result!.stored.id, button)}
				/>
			{:else}
				<FileStep
					{reading}
					{message}
					opened={flow?.file.name ?? null}
					onpick={(file) => void pick(file)}
					oncontinue={() => void go('vehicles')}
				/>
			{/if}
			<Earlier
				bind:this={earlier}
				onundone={(id) => {
					if (result?.stored.id === id) result = null;
				}}
			/>
		{:else}
			{#if news}<Notice>{news}</Notice>{/if}
			<!-- What is being checked does not change meanwhile. -->
			<div inert={busy !== null}>
				{#if step === 'vehicles'}
					<VehiclesStep {flow} {vehicles} {errors} onchange={change} />
				{:else if step === 'columns'}
					<ColumnsStep {flow} {tried} onchange={change} />
				{:else if step === 'questions'}
					<QuestionsStep {flow} {tried} onchange={change} oncolumns={() => history.back()} />
				{:else if step === 'rows'}
					<RowsStep {flow} open={place?.row ?? selected} onopen={openRow} onchange={change} />
				{:else}
					<SummaryStep {flow} onchange={change} />
				{/if}
			</div>
			{#if message}<Notice>{message}</Notice>{/if}
			<p class="visually-hidden" role="status">{busy ? label : ''}</p>
			{#if !detail}
				<div class="actions">
					<Button
						disabled={busy !== null || open > 0 || (step === 'summary' && total === 0)}
						onclick={() => void next()}
					>
						{label}
					</Button>
					{#if desktop.current}
						<Button variant="outline" onclick={() => history.back()}>{m.action_back()}</Button>
					{/if}
				</div>
				{#if step === 'summary'}<p class="hint">{m.import_undo_later()}</p>{/if}
			{/if}
		{/if}
	</main>

	<Sheet
		open={asking}
		title={m.import_leave_title()}
		closeLabel={m.action_close()}
		onclose={() => (asking = false)}
	>
		<p>{m.import_leave_text()}</p>
		<Button variant="danger" size="large" onclick={leave}>{m.import_leave()}</Button>
		<Button variant="tinted" size="large" onclick={() => (asking = false)}>
			{m.import_leave_stay()}
		</Button>
	</Sheet>
{/if}

<style>
	.hint {
		margin-top: var(--space-2);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
</style>
