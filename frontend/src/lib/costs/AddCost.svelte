<script lang="ts">
	import { onDestroy, onMount, tick, untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type Cost,
		type Vehicle,
		type VehicleSummary
	} from '#lib/api/client.ts';
	import { formatDate, formatWallTime } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import type { StopAnswer, StopProblem } from '#lib/stops/answers.ts';
	import { costDraft } from '#lib/stops/draft.ts';
	import { localDate, localTime, withOffset } from '#lib/stops/form.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, desktop, Notice, Sheet } from '#lib/ui/index.ts';
	import { uuidv7 } from '#lib/uuid.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { amountOf, readCostFailure } from './answers.ts';
	import { rememberKind } from './categories.ts';
	import CostForm from './CostForm.svelte';
	import { costEditBody, emptyCost, isTouched, type CostBody, type CostValues } from './form.ts';

	/**
	 * The form for a new cost: its ID, the draft and the way to the server. Unlike a fuel stop it is not kept for later: it needs a
	 * connection, and until it is saved the draft on this device holds what was typed.
	 */
	interface Props {
		userId: string;
		vehicle: Vehicle;
		/** The vehicle disappeared while the form was open, and no other one is chosen: nothing typed is dropped. */
		gone?: boolean;
		offline: boolean;
		onsaved: (cost: Cost) => void | Promise<void>;
		/** Cancelled, and nothing is left behind. */
		oncancel: () => void;
		/** The form was left, and what is typed stays as a draft. */
		onleft: () => void;
	}

	let { userId, vehicle, gone = false, offline, onsaved, oncancel, onleft }: Props = $props();

	/** The form for one vehicle: empty, or its draft. */
	function open(target: Vehicle) {
		const start = emptyCost(target.currency, new Date());
		const draft = costDraft.read(userId, target.id);
		return {
			start,
			values: draft ? costDraft.restore(start, draft) : { ...start },
			id: draft?.id ?? uuidv7(),
			sentAt: draft?.sentAt ?? null,
			restored: draft
		};
	}

	const opened = untrack(() => open(vehicle));
	let vehicleId = $state(untrack(() => vehicle.id));
	let start = $state.raw(opened.start);
	let values = $state<CostValues>(opened.values);
	let id = $state(opened.id);
	/** The instant as sent; while set, an earlier attempt may have arrived. */
	let sentAt = $state(opened.sentAt);
	let restored = $state.raw(opened.restored);
	/** A restored draft is written again only once something changes: it keeps its date. */
	let fresh = opened.restored !== null;
	let summary = $state.raw<VehicleSummary | null>(null);
	let problem = $state<StopProblem>(null);
	/** What the server has under this ID, after `cost_exists`. */
	let stored = $state.raw<Cost | null>(null);
	let done = false;
	/** Nobody is signed in any more: the page is left for good. */
	let away = false;
	/** The last change is stored as a draft. */
	let drafted = true;
	let form = $state<CostForm>();
	/** Another number draws the form anew. */
	let round = $state(0);

	const touched = $derived(isTouched(values, start));
	const writable = $derived(!gone && canLog(vehicle));

	onDestroy(() => {
		if (!done && !away && touched && drafted) onleft();
	});

	function restart() {
		const next = open(vehicle);
		({ start, values, id, sentAt, restored } = next);
		fresh = next.restored !== null;
		problem = null;
		stored = null;
		round += 1;
	}

	function keepDraft(target: string, current: CostValues, sent: string | null): boolean {
		const kept: Partial<CostValues> = { ...current };
		// Unless it was changed or sent, a new cost is of today.
		if (sent === null && current.date === start.date) delete kept.date;
		return costDraft.write(userId, target, {
			id,
			values: kept,
			sentAt: sent,
			savedAt: withOffset(localTime(new Date())) ?? ''
		});
	}

	// Every change goes to the draft at once: a phone may close the app at any moment.
	$effect(() => {
		const current = $state.snapshot(values);
		const [sent, target, unchanged] = [sentAt, vehicleId, fresh];
		fresh = false;
		if (done || unchanged) return;
		if (!touched && sent === null) costDraft.drop(userId, target);
		else drafted = keepDraft(target, current, sent);
	});

	/** Leaving loses nothing: nothing is typed, or it is a draft. */
	export const safe = (): boolean => drafted || (!touched && sentAt === null);

	async function loadSummary(target: string) {
		// Only the hint at the odometer depends on it.
		const found = await api.vehicleSummary(target, localDate(new Date())).catch(() => null);
		if (target === vehicleId) summary = found;
	}
	onMount(() => void loadSummary(vehicleId));

	// Another vehicle was chosen: what is typed moves along, with its ID. If that vehicle has a draft of its own, that
	// one opens and the typed values stay behind as the draft of the first.
	$effect(() => {
		const next = vehicle;
		untrack(() => {
			if (next.id === vehicleId) return;
			const before = vehicleId;
			vehicleId = next.id;
			summary = null;
			void loadSummary(next.id);
			if (!touched || costDraft.read(userId, next.id)) {
				restart();
				return;
			}
			costDraft.drop(userId, before);
			if (values.currency === start.currency) values.currency = next.currency;
			start = { ...start, currency: next.currency };
			problem = null;
			stored = null;
			form?.clear();
		});
	});

	/** Ready for typing when it opens; not over a restored draft, whose note comes first. */
	export const firstField = (): HTMLElement | null =>
		!restored && writable ? (form?.first() ?? null) : null;

	async function finish(cost: Cost) {
		done = true;
		costDraft.drop(userId, vehicleId);
		rememberKind(cost.category);
		await onsaved(cost);
	}

	async function send(body: CostBody): Promise<StopAnswer | null> {
		const sentBefore = sentAt;
		problem = null;
		sentAt = body.occurred_at;
		try {
			await finish(
				stored
					? await api.updateCost(
							vehicleId,
							id,
							costEditBody(body, $state.snapshot(values), stored, vehicle.currency)
						)
					: await api.createCost(vehicleId, { id, ...body })
			);
			return null;
		} catch (caught) {
			const failure = failureOf(caught);
			const answer = readCostFailure(failure);
			// A clear refusal stored nothing; an earlier attempt without an answer stays open.
			if (answer.problem !== 'lost') sentAt = sentBefore;
			const target = redirectFor(failure);
			if (target) {
				away = true;
				if (target === '/login') toast.show({ text: m.cost_signed_out(), ms: 12_000 });
				await goto(resolve(target), { invalidateAll: true });
				return null;
			}
			const changed = failure.kind === 'problem' && failure.code === 'version_conflict';
			if (answer.problem === 'exists' || changed) return compareStored();
			problem = answer.problem;
			// Never "kept on this device" when it is not.
			if (problem === 'lost' && !keepDraft(vehicleId, $state.snapshot(values), sentAt))
				return { ...answer, message: m.cost_lost_unsaved() };
			return answer;
		}
	}

	/** The cost is on the server with other values: show them next to the question. */
	async function compareStored(): Promise<StopAnswer> {
		try {
			stored = await api.cost(vehicleId, id);
			problem = 'exists';
			return { errors: {}, message: m.cost_exists(), problem };
		} catch (caught) {
			const failure = failureOf(caught);
			const deleted = failure.kind === 'problem' && failure.code === 'not_found';
			const answer = readCostFailure(deleted ? { ...failure, code: 'cost_deleted' } : failure);
			problem = answer.problem;
			return answer;
		}
	}

	function saveAsNew() {
		id = uuidv7();
		sentAt = null;
		stored = null;
		void form?.submit();
	}

	async function chooseVehicle(event: MouseEvent & { currentTarget: HTMLElement }) {
		const button = event.currentTarget;
		// The list on the screen still has the vehicle that is gone.
		if (problem === 'access') {
			await refreshAll();
			problem = null;
			form?.clear();
		}
		vehicleSheet.show(button);
	}

	/** "Cancel", and the sheet pulled down: asks when something would be lost. */
	export function cancel() {
		if (!touched && sentAt === null) oncancel();
		else void pushState('', { ...page.state, discardStop: true });
	}

	function discard() {
		done = true;
		costDraft.drop(userId, vehicleId);
		addEventListener('popstate', () => setTimeout(oncancel), { once: true });
		history.back();
	}

	async function startOver() {
		costDraft.drop(userId, vehicleId);
		restart();
		await tick();
		form?.focus();
	}
</script>

{#snippet before()}
	{#if offline}<Notice tone="info">{m.cost_offline()}</Notice>{/if}
	{#if restored}
		<Notice tone="info">
			{restored.sentAt
				? m.cost_restored_sent({ date: formatWallTime(restored.savedAt) })
				: m.stop_restored({ date: formatWallTime(restored.savedAt) })}
		</Notice>
		<div class="row">
			<Button variant="tinted" onclick={startOver}>{m.action_discard()}</Button>
		</div>
	{/if}
	{#if !writable}
		<Notice tone="warning">{gone ? m.stop_vehicle_gone() : m.cost_read_only()}</Notice>
		<div class="row"><Button onclick={chooseVehicle}>{m.vehicle_choose()}</Button></div>
	{/if}
{/snippet}

{#snippet choices(busy: boolean)}
	{#if problem === 'exists' && stored}
		<p>
			{m.cost_exists_stored({ amount: amountOf(stored), date: formatDate(stored.local_date) })}
		</p>
		<div class="row">
			<Button type="submit" disabled={busy}>{m.stop_exists_use_mine()}</Button>
			<Button
				variant="outline"
				disabled={busy}
				onclick={() => {
					if (stored) void finish(stored);
				}}
			>
				{m.stop_exists_keep()}
			</Button>
		</div>
	{:else if problem === 'deleted' || problem === 'taken'}
		<div class="row">
			<Button onclick={saveAsNew} disabled={busy}>{m.cost_save_as_new()}</Button>
		</div>
	{:else if problem === 'access'}
		<div class="row"><Button onclick={chooseVehicle}>{m.vehicle_choose()}</Button></div>
	{/if}
{/snippet}

{#key round}
	<CostForm
		bind:this={form}
		bind:values
		{vehicle}
		{summary}
		exactAt={sentAt}
		oncancel={desktop.current ? cancel : undefined}
		saveLabel={problem === 'lost' ? m.action_retry() : undefined}
		disabled={!writable}
		onsend={send}
		{before}
		{choices}
	/>
{/key}

<Sheet
	open={page.state.discardStop === true}
	title={m.stop_discard_title()}
	closeLabel={m.action_close()}
	onclose={() => history.back()}
>
	<p>{sentAt === null ? m.cost_discard_text() : m.cost_discard_sent()}</p>
	<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
	<Button variant="tinted" onclick={() => history.back()}>{m.stop_discard_stay()}</Button>
</Sheet>

<style>
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
		margin-bottom: var(--space-4);
	}
</style>
