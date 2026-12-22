<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		redirectFor,
		type Failure,
		type FuelStop,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { readStopFailure, type StopAnswer } from '#lib/stops/answers.ts';
	import type { StopBody } from '#lib/stops/form.ts';
	import StopForm from '#lib/stops/StopForm.svelte';
	import { Button, Cell, ListGroup } from '#lib/ui/index.ts';
	import {
		editBody,
		editLabel,
		editOf,
		isEdited,
		mergeEdit,
		rateMissing,
		shownField,
		type EditField
	} from './edit.ts';
	import PositionField from './PositionField.svelte';

	/** The form of a stored stop: saving, and what happens when the stop changed or disappeared meanwhile. */
	interface Props {
		stop: FuelStop;
		vehicle: Vehicle;
		onsaved: (stop: FuelStop) => void | Promise<void>;
		/** The stop changed elsewhere: the page behind the form shows old values. */
		onstale: (current: FuelStop) => void;
		/** The stop was deleted meanwhile, or its vehicle is no longer the user's. */
		ongone: () => void | Promise<void>;
		/** Signed out: the page is left without asking. */
		onleave: () => void;
	}

	let { stop, vehicle, onsaved, onstale, ongone, onleave }: Props = $props();

	// What the form started with. It stays when the page loads the stop again: only a conflict changes it.
	let stored = $state.raw(untrack(() => stop));
	const first = untrack(() => editOf(stop));
	let values = $state(first.form);
	let position = $state.raw(first.position);
	let conflict = $state.raw<{ kept: EditField[]; taken: EditField[] } | null>(null);
	let form = $state<StopForm>();

	const now = () => ({ form: $state.snapshot(values), position });

	/** Whether something would be lost. */
	export const edited = (): boolean => isEdited(now(), editOf(stored));

	const only = (message: string, errors: Record<string, string> = {}): StopAnswer => ({
		errors,
		message,
		problem: null
	});

	/** The answers in the words of an edit: there is no draft, and the vehicle cannot be changed. */
	function answerTo(failure: Failure): StopAnswer {
		const about = failure.kind === 'problem' && failure.code === 'odometer_out_of_order';
		if (about || failure.kind === 'validation') return readStopFailure(failure, values);
		return only(failure.kind === 'network' ? m.detail_not_sent() : failureMessage(failure));
	}

	async function send(body: StopBody): Promise<StopAnswer | null> {
		conflict = null;
		if (rateMissing(now(), stored, vehicle.currency)) {
			return only(m.error_check_fields(), { fx_rate: m.field_required() });
		}
		try {
			await onsaved(await api.updateFuelStop(vehicle.id, stored.id, editBody(body, now(), stored)));
			return null;
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				onleave();
				await goto(resolve(target), { invalidateAll: true });
				return null;
			}
			const code = failure.kind === 'problem' ? failure.code : '';
			if (code === 'not_found') {
				await ongone();
				return null;
			}
			if (failure.kind === 'problem' && code === 'version_conflict' && failure.current) {
				const current = failure.current as FuelStop;
				const merged = mergeEdit(editOf(stored), now(), editOf(current));
				if (merged.same) {
					await onsaved(current);
					return null;
				}
				values = merged.values.form;
				position = merged.values.position;
				stored = current;
				conflict = { kept: merged.kept, taken: merged.taken };
				onstale(current);
				return only(m.detail_conflict());
			}
			return answerTo(failure);
		}
	}

	function useCurrent() {
		({ form: values, position } = editOf(stored));
		conflict = null;
		form?.clear();
	}

	const shown = (field: EditField) => shownField(stored, field) ?? m.vehicle_value_none();
</script>

{#snippet choices(busy: boolean)}
	{#if conflict}
		{#if conflict.kept.length + conflict.taken.length > 0}
			<ListGroup header={m.vehicle_conflict_title()}>
				{#each conflict.kept as field (field)}
					<Cell
						label={editLabel[field]()}
						hint={m.vehicle_conflict_kept({ value: shown(field) })}
					/>
				{/each}
				{#each conflict.taken as field (field)}
					<Cell
						label={editLabel[field]()}
						hint={m.vehicle_conflict_taken({ value: shown(field) })}
					/>
				{/each}
			</ListGroup>
		{/if}
		<Button variant="outline" onclick={useCurrent} disabled={busy}>
			{m.vehicle_conflict_use()}
		</Button>
	{/if}
{/snippet}

{#snippet station()}
	<PositionField bind:position />
{/snippet}

<StopForm
	bind:this={form}
	bind:values
	{vehicle}
	exactAt={stored.occurred_at}
	onsend={send}
	{choices}
	{station}
/>
