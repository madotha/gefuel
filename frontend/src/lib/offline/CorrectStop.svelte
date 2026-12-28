<script lang="ts">
	import { onDestroy, onMount, untrack } from 'svelte';
	import { api, failureOf, type Failure, type FuelStop, type Vehicle } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { readStopFailure, type StopAnswer, type StopProblem } from '#lib/stops/answers.ts';
	import { isTouched, tripsOf, valuesOfBody, type StopBody } from '#lib/stops/form.ts';
	import StopChoices from '#lib/stops/StopChoices.svelte';
	import StopForm from '#lib/stops/StopForm.svelte';
	import { ListGroup, SelectField } from '#lib/ui/index.ts';
	import { uuidv7 } from '#lib/uuid.ts';
	import { isArchived, vehiclesFor } from '#lib/vehicles/vehicles.ts';
	import { outbox } from './outbox.svelte.ts';
	import type { NewEntry, OutboxEntry } from './store.ts';

	/**
	 * The form for a stop the server refused. It stays in the outbox as it is until it is saved again; then the corrected
	 * request takes its place, under the same ID, and is sent.
	 */
	interface Props {
		entry: OutboxEntry;
		/** Those the user sees; at least one the stop can go to. */
		vehicles: Vehicle[];
		/** On the server; null: another tab has sent it. */
		onsaved: (stop: FuelStop | null) => void | Promise<void>;
		/** On this device again, waiting. */
		onkept: (entry: OutboxEntry) => void | Promise<void>;
		/** In the sheet of the desktop, "Cancel" stands next to the save button. */
		oncancel?: () => void;
	}

	let { entry, vehicles, onsaved, onkept, oncancel }: Props = $props();

	/** As it is in the outbox. */
	let current = $state.raw(untrack(() => entry));
	let id = $state(untrack(() => entry.id));
	const start = untrack(() => valuesOfBody(entry.body, entry.vehicle_currency));
	let values = $state({ ...start });
	const own = $derived(vehiclesFor(vehicles, entry));
	const before = untrack(() => (own.some((v) => v.id === entry.vehicle) ? entry.vehicle : ''));
	// Without the old one the app asks and never guesses.
	let vehicleId = $state(before);
	const chosen = $derived(own.find((vehicle) => vehicle.id === vehicleId) ?? null);
	const vehicle = $derived<Vehicle>(
		chosen ?? {
			...own[0],
			id: entry.vehicle,
			name: entry.vehicle_name,
			currency: entry.vehicle_currency,
			tank_capacity_l: null
		}
	);
	let problem = $state<StopProblem>(null);
	let stored = $state.raw<FuelStop | null>(null);
	let form = $state<StopForm>();
	let here = true;
	/** The corrected stop is in the outbox: leaving the form loses nothing. */
	let safeNow = false;
	onDestroy(() => (here = false));

	/** Whether something would be lost. */
	export const edited = (): boolean =>
		!safeNow && (isTouched($state.snapshot(values), start) || vehicleId !== before);

	const only = (message: string): StopAnswer => ({ errors: {}, message, problem: null });

	function answerTo(failure: Failure): StopAnswer {
		const answer = readStopFailure(failure, values);
		problem = answer.problem;
		// This form has no draft: the stop in the outbox is what stays.
		return problem === 'lost' ? only(m.detail_not_sent()) : answer;
	}

	async function explain(failure: Failure): Promise<StopAnswer> {
		const code = failure.kind === 'problem' ? failure.code : '';
		if (code !== 'stop_exists' && code !== 'version_conflict') return answerTo(failure);
		try {
			stored = await api.fuelStop(current.vehicle, id);
			problem = 'exists';
			return { errors: {}, message: m.stop_exists(), problem };
		} catch (caught) {
			const later = failureOf(caught);
			const deleted = later.kind === 'problem' && later.code === 'not_found';
			return answerTo(deleted ? { ...later, code: 'stop_deleted' } : later);
		}
	}

	onMount(async () => {
		if (!current.failure) return;
		const answer = await explain(current.failure);
		if (here) await form?.show(answer);
	});

	/** The server has the stop, with the values the user wants: the outbox no longer needs it. */
	async function settled(stop: FuelStop) {
		await outbox.discard(current).catch(() => false);
		await onsaved(stop);
	}

	async function send(body: StopBody): Promise<StopAnswer | null> {
		if (chosen === null) return only(m.stop_choose_vehicle());
		problem = null;
		if (stored) {
			try {
				await settled(
					await api.updateFuelStop(current.vehicle, id, {
						...body,
						...tripsOf(body),
						refresh_fx_rate: body.fx_rate === null,
						version: stored.version
					})
				);
				return null;
			} catch (caught) {
				return explain(failureOf(caught));
			}
		}
		const next: NewEntry = {
			id,
			user: current.user,
			vehicle: chosen.id,
			vehicle_name: chosen.name,
			vehicle_currency: chosen.currency,
			body: { id, ...body },
			saved_at: current.saved_at
		};
		const safe: { entry?: OutboxEntry } = {};
		let outcome;
		try {
			outcome = await outbox.save(
				next,
				(entry) => {
					safe.entry = entry;
					safeNow = true;
				},
				current.id
			);
		} catch {
			return only(m.waiting_store_failed());
		}
		if (!here) {
			outbox.passOn(outcome);
			return null;
		}
		if (outcome.kind === 'refused') {
			current = outcome.entry;
			safeNow = false;
			return explain(outcome.entry.failure ?? { kind: 'network' });
		}
		if (outcome.kind === 'waiting') await onkept(safe.entry ?? current);
		else await onsaved(outcome.kind === 'confirmed' ? outcome.stop : null);
		return null;
	}

	function saveAsNew() {
		id = uuidv7();
		stored = null;
		void form?.submit();
	}
</script>

{#snippet vehicleChoice()}
	{#if own.length > 1 || chosen === null}
		<ListGroup>
			<li class="choice">
				<SelectField
					label={m.detail_vehicle()}
					options={own.map((each) => ({
						value: each.id,
						label: isArchived(each) ? m.vehicle_in_archive({ name: each.name }) : each.name
					}))}
					placeholder={m.vehicle_choose()}
					bind:value={vehicleId}
				/>
			</li>
		</ListGroup>
	{/if}
{/snippet}

{#snippet choices(busy: boolean)}
	<StopChoices {problem} {stored} {busy} onkeep={settled} onnew={saveAsNew} />
{/snippet}

<StopForm
	bind:this={form}
	bind:values
	{vehicle}
	exactAt={current.body.occurred_at}
	onsend={send}
	stopId={id}
	{oncancel}
	before={vehicleChoice}
	{choices}
/>

<style>
	.choice {
		padding: var(--space-2) var(--space-4);
	}
</style>
