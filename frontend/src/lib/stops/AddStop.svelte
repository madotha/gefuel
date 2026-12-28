<script lang="ts">
	import { flushSync, onDestroy, onMount, tick, untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import {
		api,
		failureOf,
		redirectFor,
		type FuelStop,
		type Vehicle,
		type VehicleSummary
	} from '#lib/api/client.ts';
	import { formatWallTime } from '#lib/number.ts';
	import { saveSummary, savedSummary, unreachable } from '#lib/offline/cache.ts';
	import { device } from '#lib/offline/device.ts';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import { waitingStops, withWaiting } from '#lib/offline/provisional.ts';
	import type { NewEntry, OutboxEntry } from '#lib/offline/store.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, desktop, Notice, Sheet } from '#lib/ui/index.ts';
	import { uuidv7 } from '#lib/uuid.ts';
	import { vehicleSheet } from '#lib/vehicles/sheet.svelte.ts';
	import { canLog, isArchived } from '#lib/vehicles/vehicles.ts';
	import { readStopFailure, type StopAnswer, type StopProblem } from './answers.ts';
	import {
		draftOf,
		dropDraft,
		phonePlaceOf,
		readDraft,
		restoreValues,
		writeDraft
	} from './draft.ts';
	import {
		emptyStop,
		isTouched,
		localDate,
		localTime,
		tripsOf,
		withOffset,
		type StopBody,
		type StopValues
	} from './form.ts';
	import { adding, closeAdd } from './adding.svelte.ts';
	import { Nearby } from './nearby.svelte.ts';
	import StopChoices from './StopChoices.svelte';
	import StopForm from './StopForm.svelte';

	/**
	 * The form for a new stop: what only a new one has, its ID, the draft and the way to the server. Saving puts the stop
	 * into the outbox first and sends it from there, so from then on nothing can lose it. What the server refuses at once
	 * comes back into the form. A device that stores nothing sends directly, and the draft holds what was typed.
	 */
	interface Props {
		userId: string;
		vehicle: Vehicle;
		/** The vehicle disappeared while the form was open, and no other one is chosen: nothing typed is dropped. */
		gone?: boolean;
		/** The stop is saved; the caller says so and leaves. */
		onsaved: (stop: FuelStop | null) => void | Promise<void>;
		/** The stop is safe on this device and is sent later. */
		onkept: (entry: OutboxEntry) => void | Promise<void>;
		/** Cancelled, and nothing is left behind. */
		oncancel: () => void;
		/** The form was left with "Back" or a link, and what is typed stays as a draft. */
		onleft: () => void;
	}

	let { userId, vehicle, gone = false, onsaved, onkept, oncancel, onleft }: Props = $props();

	/** The form for one vehicle: empty, or its draft. */
	function open(target: Vehicle) {
		// Opened from a station: it is there from the start, so nothing is typed yet. A draft gets it, too, unless that was
		// sent already: then it has to stay what it is.
		const at = adding.station;
		const start = { ...emptyStop(target.currency, new Date()), ...at };
		const draft = readDraft(userId, target.id);
		const kept = draft ? restoreValues(start, draft) : { ...start };
		return {
			start,
			values: draft && draft.sentAt === null ? { ...kept, ...at } : kept,
			id: draft?.id ?? uuidv7(),
			sentAt: draft?.sentAt ?? null,
			timed: draft?.values.occurred_at !== undefined,
			restored: draft
		};
	}

	const first = untrack(() => open(vehicle));
	let vehicleId = $state(untrack(() => vehicle.id));
	let start = $state.raw(first.start);
	let values = $state<StopValues>(first.values);
	let id = $state(first.id);
	/** The time as sent; while set, an earlier attempt may have arrived. */
	let sentAt = $state(first.sentAt);
	/** The person has changed the time, or it was sent: the clock does not touch it any more. */
	let timed = first.timed;
	let restored = $state.raw(first.restored);
	/** A restored draft is written again only once something changes: it keeps its date. */
	let fresh = first.restored !== null;
	/** The phone's location for the station, only while this form is open. */
	const nearby = new Nearby(() => sentAt === null);
	nearby.restore(phonePlaceOf(first.restored));
	let summary = $state.raw<VehicleSummary | null>(null);
	let problem = $state<StopProblem>(null);
	/** What the server has under this ID, after `stop_exists`. */
	let stored = $state.raw<FuelStop | null>(null);
	let done = false;
	/** The stop is in the outbox and being sent: it needs no draft. */
	let held = false;
	/** A refused stop that could not go back into a draft and is still in the outbox. */
	let left: OutboxEntry | null = null;
	let here = true;
	/** Sending failed because nobody is signed in any more: the page is left for good. */
	let away = false;
	/** The last change is stored as a draft. */
	let drafted = true;
	onDestroy(() => {
		here = false;
		if (!done && !held && !away && touched && drafted) onleft();
	});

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
		timed = next.timed;
		nearby.restore(phonePlaceOf(next.restored));
		restored = next.restored;
		fresh = next.restored !== null;
		problem = null;
		stored = null;
		round += 1;
	}

	$effect(() => {
		// Also when the old time is typed again afterwards.
		if (values.occurred_at !== start.occurred_at) timed = true;
	});

	/** A new stop is now: its time follows the clock when the app comes back to the foreground, and at saving. */
	function followClock() {
		if (timed || values.occurred_at !== start.occurred_at) return;
		if (sentAt !== null || stored || held || done) return;
		const now = localTime(new Date());
		if (now === start.occurred_at) return;
		// That is no change by the person: the draft keeps its date.
		fresh = true;
		start = { ...start, occurred_at: now };
		values.occurred_at = now;
		// What depends on the time (the phone's place) has to follow before the stop is sent.
		flushSync();
	}

	// Every change goes to the draft at once: a phone may close the app at any moment.
	$effect(() => {
		const current = $state.snapshot(values);
		const sent = sentAt;
		const target = vehicleId;
		const unchanged = fresh;
		fresh = false;
		if (done || held || unchanged) return;
		if (!touched && sent === null) {
			dropDraft(userId, target);
			return;
		}
		drafted = keepDraft(target, current, sent);
	});

	/** Leaving loses nothing: nothing is typed, or it is a draft. */
	export const safe = (): boolean => held || drafted || (!touched && sentAt === null);

	/** False: this device does not store it. */
	function keepDraft(target: string, current: StopValues, sent: string | null): boolean {
		const place = nearby.holds(current.station_lat, current.station_lon) ? nearby.place : null;
		return writeDraft(
			userId,
			target,
			draftOf({
				id,
				values: current,
				sentAt: sent,
				savedAt: withOffset(localTime(new Date())) ?? '',
				timeChanged: timed,
				locatedAt: place?.at ?? null
			})
		);
	}

	// On the desktop the page stays usable beside the form: another station was chosen there.
	let taken = untrack(() => adding.station);
	$effect(() => {
		const at = adding.station;
		untrack(() => {
			if (at === taken) return;
			taken = at;
			if (at === null || sentAt !== null || held || done) return;
			nearby.forget();
			Object.assign(values, at);
		});
	});

	async function loadSummary(target: string) {
		let found: VehicleSummary | null = null;
		try {
			found = await api.vehicleSummary(target, localDate(new Date()));
			void saveSummary(userId, target, found);
		} catch (caught) {
			if (unreachable(failureOf(caught))) found = await savedSummary(userId, target);
		}
		// Only hints and warnings depend on it; the server checks everything itself.
		if (target === vehicleId) summary = found;
	}

	/** With the stops that wait on this device: the last reading may be among them. */
	const hints = $derived(
		withWaiting(
			summary,
			waitingStops(
				outbox.entries.filter((entry) => entry.vehicle === vehicleId && entry.id !== id),
				null
			)
		)
	);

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
			nearby.leave(values.station_lat, values.station_lon);
			if (values.currency === start.currency) values.currency = next.currency;
			start = { ...start, currency: next.currency };
			problem = null;
			stored = null;
			form?.clear();
		});
	});

	onMount(() => {
		void loadSummary(vehicleId);
		if (restored) void leaveToOutbox(restored.id);
	});

	/** Ready for typing when it opens: the first field; not over a restored draft, whose note comes first. */
	export const firstField = (): HTMLElement | null =>
		!restored && writable ? (form?.first() ?? null) : null;

	/** The app was closed just as the stop went into the outbox: it is there, so the draft is of no use any more. */
	async function leaveToOutbox(draft: string) {
		const entry = await device.get(userId, draft).catch(() => null);
		if (entry === null || draft !== id || held || !here) return;
		dropDraft(userId, vehicleId);
		restart();
	}

	async function finish(stop: FuelStop) {
		done = true;
		dropDraft(userId, vehicleId);
		if (left) await outbox.discard(left).catch(() => false);
		await onsaved(stop);
	}

	async function send(body: StopBody): Promise<StopAnswer | null> {
		// A stored stop is changed by an edit, which needs a connection.
		if (stored) return sendDirectly(body);
		const entry: NewEntry = {
			id,
			user: userId,
			vehicle: vehicle.id,
			vehicle_name: vehicle.name,
			vehicle_currency: vehicle.currency,
			body: { id, ...body },
			saved_at: new Date().toISOString(),
			unanswered: sentAt !== null
		};
		const target = vehicleId;
		problem = null;
		// What is sent stays what it is: a location that comes later is too late.
		nearby.cancel();
		held = true;
		const safe: { entry?: OutboxEntry } = {};
		let outcome;
		try {
			outcome = await outbox.save(
				entry,
				(stored) => {
					safe.entry = stored;
					left = null;
					// Only now: until here the draft was the only copy.
					dropDraft(userId, target);
				},
				// Under a new ID it takes the place of the old one, in one step.
				left?.id
			);
		} catch {
			held = false;
			return sendDirectly(body);
		}
		if (!here || entry.id !== id || target !== vehicleId) {
			// The form was left, or shows another vehicle's stop by now: this one goes its way through the outbox.
			held = false;
			outbox.passOn(outcome);
			return null;
		}
		switch (outcome.kind) {
			case 'confirmed':
			case 'gone':
				done = true;
				await onsaved(outcome.kind === 'confirmed' ? outcome.stop : null);
				return null;
			case 'waiting': {
				done = true;
				const { pause } = outcome;
				if (pause === 'signed-out' || pause === 'other-account') {
					toast.show({ text: m.waiting_signed_out(), ms: 12_000 });
					// The sheet is a step on top of its page, which must not be replaced.
					await closeAdd();
					await goto(resolve('/'), { replaceState: true, invalidateAll: true });
				} else if (safe.entry) await onkept(safe.entry);
				return null;
			}
			case 'refused':
				return takeBack(outcome.entry);
		}
	}

	/** Refused while the user is still here: the stop goes back into the form, and out of the outbox once it is a draft. */
	async function takeBack(entry: OutboxEntry): Promise<StopAnswer> {
		const failure = entry.failure ?? { kind: 'network' as const };
		sentAt = entry.unanswered ? entry.body.occurred_at : null;
		held = false;
		const kept = keepDraft(vehicleId, $state.snapshot(values), sentAt);
		const out = kept && (await outbox.discard(entry).catch(() => false));
		left = out ? null : entry;
		const answer = readStopFailure(failure, values);
		if (answer.problem === 'exists') return compareStored();
		problem = answer.problem;
		return answer;
	}

	async function sendDirectly(body: StopBody): Promise<StopAnswer | null> {
		const sentBefore = sentAt;
		problem = null;
		// What is sent stays what it is: a location that comes later is too late.
		nearby.cancel();
		sentAt = body.occurred_at;
		try {
			await finish(
				stored
					? await api.updateFuelStop(vehicleId, id, {
							...body,
							...tripsOf(body),
							// Without a typed rate the automatic one, as when it is created.
							refresh_fx_rate: body.fx_rate === null,
							version: stored.version
						})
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
				away = true;
				if (target === '/login') toast.show({ text: m.stop_signed_out(), ms: 12_000 });
				await goto(resolve(target), { invalidateAll: true });
				return null;
			}
			const changed = failure.kind === 'problem' && failure.code === 'version_conflict';
			if (answer.problem === 'exists' || changed) return compareStored();
			problem = answer.problem;
			// Never "kept on this device" when it is not.
			if (problem === 'lost' && !keepDraft(vehicleId, $state.snapshot(values), sentAt)) {
				return { ...answer, message: m.stop_lost_unsaved() };
			}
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
		// It was sent with this time.
		timed = true;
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

	/** "Cancel", and the sheet pulled down: asks when something would be lost. The back gesture only leaves; the draft stays. */
	export function cancel() {
		// Being saved: there is nothing to discard any more.
		if (held) oncancel();
		else if (!touched && sentAt === null) oncancel();
		else pushState('', { ...page.state, discardStop: true });
	}

	function discard() {
		done = true;
		dropDraft(userId, vehicleId);
		if (left) void outbox.discard(left).catch(() => false);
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

<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') followClock();
	}}
/>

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
		<Notice tone="warning">
			{gone ? m.stop_vehicle_gone() : isArchived(vehicle) ? m.stop_archived() : m.stop_read_only()}
		</Notice>
		<div class="row"><Button onclick={chooseVehicle}>{m.vehicle_choose()}</Button></div>
	{/if}
{/snippet}

{#snippet choices(busy: boolean)}
	<StopChoices
		{problem}
		{stored}
		{busy}
		onkeep={finish}
		onnew={saveAsNew}
		onvehicle={chooseVehicle}
	/>
{/snippet}

{#key round}
	<StopForm
		bind:this={form}
		bind:values
		{vehicle}
		summary={hints}
		exactAt={sentAt}
		{nearby}
		stopId={id}
		oncancel={desktop.current ? cancel : undefined}
		saveLabel={problem === 'lost' ? m.action_retry() : undefined}
		disabled={!writable}
		onsubmitting={followClock}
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
</style>
