<script lang="ts">
	import { onMount, tick, untrack } from 'svelte';
	import { goto, pushState, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type FuelStop,
		type Vehicle,
		type VehicleSummary
	} from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals, formatNumber, formatWallTime } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, Notice, Sheet } from '#lib/ui/index.ts';
	import { uuidv7 } from '#lib/uuid.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { readStopFailure, type StopAnswer, type StopProblem } from './answers.ts';
	import { dropDraft, readDraft, restoreValues, writeDraft } from './draft.ts';
	import {
		emptyStop,
		isTouched,
		localDate,
		localTime,
		withOffset,
		type StopBody,
		type StopValues
	} from './form.ts';
	import StopForm from './StopForm.svelte';

	/** The form for a new stop: what only a new one has, its ID, the draft and trying again. */
	interface Props {
		userId: string;
		vehicle: Vehicle;
		/** The vehicle disappeared while the form was open, and no other one is chosen: nothing typed is dropped. */
		gone?: boolean;
		/** The stop is saved; the caller says so and leaves. */
		onsaved: (stop: FuelStop) => void | Promise<void>;
		/** Cancelled, and nothing is left behind. */
		oncancel: () => void;
	}

	let { userId, vehicle, gone = false, onsaved, oncancel }: Props = $props();

	/** The form for one vehicle: empty, or its draft. */
	function open(target: Vehicle) {
		const start = emptyStop(target.currency, new Date());
		const draft = readDraft(userId, target.id);
		return {
			start,
			values: draft ? restoreValues(start, draft) : { ...start },
			id: draft?.id ?? uuidv7(),
			sentAt: draft?.sentAt ?? null,
			restored: draft
		};
	}

	const first = untrack(() => open(vehicle));
	let vehicleId = $state(untrack(() => vehicle.id));
	let start = $state.raw(first.start);
	let values = $state<StopValues>(first.values);
	let id = first.id;
	/** The time as sent; while set, an earlier attempt may have arrived. */
	let sentAt = $state(first.sentAt);
	let restored = $state.raw(first.restored);
	/** A restored draft is written again only once something changes: it keeps its date. */
	let fresh = first.restored !== null;
	let summary = $state.raw<VehicleSummary | null>(null);
	let problem = $state<StopProblem>(null);
	/** What the server has under this ID, after `stop_exists`. */
	let stored = $state.raw<FuelStop | null>(null);
	let done = false;

	let form = $state<StopForm>();
	/** Another number draws the form anew. */
	let round = $state(0);

	const touched = $derived(isTouched(values, start));
	const writable = $derived(!gone && canLog(vehicle));

	function restart() {
		const next = open(vehicle);
		start = next.start;
		values = next.values;
		id = next.id;
		sentAt = next.sentAt;
		restored = next.restored;
		fresh = next.restored !== null;
		problem = null;
		stored = null;
		round += 1;
	}

	// Every change goes to the draft at once: a phone may close the app at any moment.
	$effect(() => {
		const current = $state.snapshot(values);
		const sent = sentAt;
		const target = vehicleId;
		const unchanged = fresh;
		fresh = false;
		if (done || unchanged) return;
		if (!touched && sent === null) {
			dropDraft(userId, target);
			return;
		}
		const { occurred_at, ...rest } = current;
		const timeCounts = sent !== null || occurred_at !== start.occurred_at;
		writeDraft(userId, target, {
			id,
			values: timeCounts ? current : rest,
			sentAt: sent,
			savedAt: withOffset(localTime(new Date())) ?? ''
		});
	});

	async function loadSummary(target: string) {
		const found = await api.vehicleSummary(target, localDate(new Date())).catch(() => null);
		// Only hints and warnings depend on it; the server checks everything itself.
		if (target === vehicleId) summary = found;
	}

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
			if (!touched || readDraft(userId, next.id)) {
				restart();
				return;
			}
			dropDraft(userId, before);
			if (values.currency === start.currency) values.currency = next.currency;
			start = { ...start, currency: next.currency };
			problem = null;
			stored = null;
			form?.clear();
		});
	});

	onMount(() => {
		void loadSummary(vehicleId);
		// Ready for typing; not over a restored draft, whose note comes first.
		if (!restored && writable) form?.focus();
	});

	async function finish(stop: FuelStop) {
		done = true;
		dropDraft(userId, vehicleId);
		await onsaved(stop);
	}

	async function send(body: StopBody): Promise<StopAnswer | null> {
		const sentBefore = sentAt;
		problem = null;
		sentAt = body.occurred_at;
		try {
			await finish(
				stored
					? await api.updateFuelStop(vehicleId, id, { ...body, version: stored.version })
					: await api.createFuelStop(vehicleId, { id, ...body })
			);
			return null;
		} catch (caught) {
			const failure = failureOf(caught);
			const answer = readStopFailure(failure, values);
			// A clear refusal stored nothing; an earlier attempt without an answer stays open.
			if (answer.problem !== 'lost') sentAt = sentBefore;
			const target = redirectFor(failure);
			if (target) {
				if (target === '/login') toast.show({ text: m.stop_signed_out(), ms: 12_000 });
				await goto(resolve(target), { invalidateAll: true });
				return null;
			}
			const changed = failure.kind === 'problem' && failure.code === 'version_conflict';
			if (answer.problem === 'exists' || changed) return compareStored();
			problem = answer.problem;
			return answer;
		}
	}

	/** The stop is on the server with other values: show them next to the question. */
	async function compareStored(): Promise<StopAnswer> {
		try {
			stored = await api.fuelStop(vehicleId, id);
			problem = 'exists';
			return { errors: {}, message: m.stop_exists(), problem };
		} catch (caught) {
			const failure = failureOf(caught);
			const deleted = failure.kind === 'problem' && failure.code === 'not_found';
			const answer = readStopFailure(
				deleted ? { ...failure, code: 'stop_deleted' } : failure,
				values
			);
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

	/** The page's "Cancel": asks when something would be lost. The back gesture only leaves; the draft stays. */
	export function cancel() {
		if (!touched && sentAt === null) oncancel();
		else pushState('', { ...page.state, discardStop: true });
	}

	function discard() {
		done = true;
		dropDraft(userId, vehicleId);
		addEventListener('popstate', () => setTimeout(oncancel), { once: true });
		history.back();
	}

	async function startOver() {
		dropDraft(userId, vehicleId);
		restart();
		await tick();
		form?.focus();
	}
</script>

{#snippet before()}
	{#if restored}
		<Notice tone="info">
			{restored.sentAt
				? m.stop_restored_sent({ date: formatWallTime(restored.savedAt) })
				: m.stop_restored({ date: formatWallTime(restored.savedAt) })}
		</Notice>
		<div class="row">
			<Button variant="tinted" onclick={startOver}>{m.action_discard()}</Button>
		</div>
	{/if}
	{#if !writable}
		<Notice tone="warning">{gone ? m.stop_vehicle_gone() : m.stop_read_only()}</Notice>
		<div class="row"><Button onclick={chooseVehicle}>{m.vehicle_choose()}</Button></div>
	{/if}
{/snippet}

{#snippet choices(busy: boolean)}
	{#if problem === 'exists' && stored}
		<p class="stored">
			{m.stop_exists_stored({
				litres: formatNumber(stored.volume_l),
				amount: `${formatDecimals(stored.paid_total, currencyDecimals(stored.currency))} ${stored.currency}`,
				date: formatWallTime(stored.occurred_at)
			})}
		</p>
		<div class="row">
			<Button type="submit" disabled={busy}>{m.stop_exists_use_mine()}</Button>
			<Button variant="outline" onclick={() => stored && finish(stored)} disabled={busy}>
				{m.stop_exists_keep()}
			</Button>
		</div>
	{:else if problem === 'deleted' || problem === 'taken'}
		<div class="row">
			<Button onclick={saveAsNew} disabled={busy}>{m.stop_save_as_new()}</Button>
		</div>
	{:else if problem === 'access'}
		<div class="row"><Button onclick={chooseVehicle}>{m.vehicle_choose()}</Button></div>
	{/if}
{/snippet}

{#key round}
	<StopForm
		bind:this={form}
		bind:values
		{vehicle}
		{summary}
		exactAt={sentAt}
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
	returnFocus={document.querySelector<HTMLElement>('header button')}
>
	<p>{sentAt === null ? m.stop_discard_text() : m.stop_discard_sent()}</p>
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
	.stored {
		margin-bottom: var(--space-3);
	}
</style>
