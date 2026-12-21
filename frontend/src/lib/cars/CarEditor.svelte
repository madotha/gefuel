<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Car } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice } from '#lib/ui/index.ts';
	import CarFields from './CarFields.svelte';
	import { checkCar, fieldLabel, mergeCar, shownValue, valuesOf, type CarField } from './form.ts';

	interface Props {
		car: Car;
		onsaved: () => void | Promise<void>;
		/** The car changed elsewhere: the page behind the form shows old values. */
		onstale: () => void | Promise<void>;
		/** The car was deleted meanwhile, or is no longer the user's. */
		ongone: () => void | Promise<void>;
	}

	let { car, onsaved, onstale, ongone }: Props = $props();

	// What the form started with. It stays when the page loads the car again: only a conflict or a tap changes it.
	let base = $state(untrack(() => valuesOf(car)));
	let version = untrack(() => car.version);
	let values = $state(untrack(() => valuesOf(car)));
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});
	let conflict = $state<{ current: Car; kept: CarField[]; taken: CarField[] } | null>(null);

	const shown = (current: Car, field: CarField) => shownValue(current, field) ?? m.car_value_none();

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
		const checked = checkCar(values);
		errors = checked.errors ?? {};
		if (checked.errors) {
			message = m.error_check_fields();
			return;
		}
		busy = true;
		try {
			await api.updateCar(car.id, { ...checked.body, version });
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
				const current = failure.current as Car;
				const now = valuesOf(current);
				const merged = mergeCar(base, values, now);
				values = merged.values;
				base = now;
				version = current.version;
				conflict = { current, kept: merged.kept, taken: merged.taken };
				await onstale();
				return;
			}
			if (code === 'not_found') {
				await ongone();
				return;
			}
			conflict = null;
			if (code === 'currency_locked') {
				values.currency = base.currency;
				errors = { currency: 'locked' };
				message = m.car_currency_reset({ currency: base.currency });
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
	<CarFields part="main" bind:values {errors} currencyHint={m.car_currency_edit_hint()} />
	<CarFields part="more" bind:values {errors} />
	{#if conflict}
		<Notice tone="warning">{m.car_conflict()}</Notice>
		{#if conflict.kept.length + conflict.taken.length > 0}
			<ListGroup header={m.car_conflict_title()}>
				{#each conflict.kept as field (field)}
					<Cell
						label={fieldLabel[field]()}
						hint={m.car_conflict_kept({ value: shown(conflict.current, field) })}
					/>
				{/each}
				{#each conflict.taken as field (field)}
					<Cell
						label={fieldLabel[field]()}
						hint={m.car_conflict_taken({ value: shown(conflict.current, field) })}
					/>
				{/each}
			</ListGroup>
		{/if}
	{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	<div class="actions">
		<Button type="submit" disabled={busy}>{m.action_save()}</Button>
		{#if conflict}
			<Button variant="outline" onclick={useCurrent} disabled={busy}>{m.car_conflict_use()}</Button>
		{/if}
	</div>
</form>
