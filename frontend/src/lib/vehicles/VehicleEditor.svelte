<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice } from '#lib/ui/index.ts';
	import VehicleFields from './VehicleFields.svelte';
	import {
		checkVehicle,
		fieldLabel,
		mergeVehicle,
		shownValue,
		valuesOf,
		type VehicleField
	} from './form.ts';

	interface Props {
		vehicle: Vehicle;
		onsaved: () => void | Promise<void>;
		/** The vehicle changed elsewhere: the page behind the form shows old values. */
		onstale: () => void | Promise<void>;
		/** The vehicle was deleted meanwhile, or is no longer the user's. */
		ongone: () => void | Promise<void>;
	}

	let { vehicle, onsaved, onstale, ongone }: Props = $props();

	// What the form started with. It stays when the page loads the vehicle again: only a conflict or a tap changes it.
	let base = $state(untrack(() => valuesOf(vehicle)));
	let version = untrack(() => vehicle.version);
	let values = $state(untrack(() => valuesOf(vehicle)));
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});
	let conflict = $state<{ current: Vehicle; kept: VehicleField[]; taken: VehicleField[] } | null>(
		null
	);

	const shown = (current: Vehicle, field: VehicleField) =>
		shownValue(current, field) ?? m.vehicle_value_none();

	function useCurrent() {
		if (!conflict) return;
		values = valuesOf(conflict.current);
		conflict = null;
		errors = {};
		message = '';
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		message = '';
		const checked = checkVehicle(values);
		errors = checked.errors ?? {};
		if (checked.errors) {
			message = m.error_check_fields();
			return;
		}
		busy = true;
		try {
			await api.updateVehicle(vehicle.id, { ...checked.body, version });
			await onsaved();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const code = failure.kind === 'problem' ? failure.code : '';
			if (failure.kind === 'problem' && code === 'version_conflict' && failure.current) {
				const current = failure.current as Vehicle;
				const now = valuesOf(current);
				const merged = mergeVehicle(base, values, now);
				values = merged.values;
				base = now;
				version = current.version;
				conflict = { current, kept: merged.kept, taken: merged.taken };
				await onstale();
				return;
			}
			// Archived meanwhile: the page has no form for it any more, and says why.
			if (code === 'not_found' || code === 'vehicle_archived') {
				await ongone();
				return;
			}
			conflict = null;
			if (code === 'currency_locked') {
				values.currency = base.currency;
				errors = { currency: 'locked' };
				message = m.vehicle_currency_reset({ currency: base.currency });
				return;
			}
			errors = fieldErrors(failure);
			message = failureMessage(failure);
		} finally {
			busy = false;
		}
	}
</script>

<form onsubmit={save}>
	<VehicleFields part="main" bind:values {errors} currencyHint={m.vehicle_currency_edit_hint()} />
	<VehicleFields part="more" bind:values {errors} />
	{#if conflict}
		<Notice tone="warning">{m.vehicle_conflict()}</Notice>
		{#if conflict.kept.length + conflict.taken.length > 0}
			<ListGroup header={m.vehicle_conflict_title()}>
				{#each conflict.kept as field (field)}
					<Cell
						label={fieldLabel[field]()}
						hint={m.vehicle_conflict_kept({ value: shown(conflict.current, field) })}
					/>
				{/each}
				{#each conflict.taken as field (field)}
					<Cell
						label={fieldLabel[field]()}
						hint={m.vehicle_conflict_taken({ value: shown(conflict.current, field) })}
					/>
				{/each}
			</ListGroup>
		{/if}
	{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	<div class="actions">
		<Button type="submit" disabled={busy}>{m.action_save()}</Button>
		{#if conflict}
			<Button variant="outline" onclick={useCurrent} disabled={busy}>
				{m.vehicle_conflict_use()}
			</Button>
		{/if}
	</div>
</form>
