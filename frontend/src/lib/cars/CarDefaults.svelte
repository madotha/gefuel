<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Car, type Me } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, SelectField } from '#lib/ui/index.ts';
	import CurrencyField from './CurrencyField.svelte';

	interface Props {
		me: Me;
		cars: Car[] | null;
	}

	let { me, cars }: Props = $props();

	let carId = $state(untrack(() => me.default_car_id ?? ''));
	let currency = $state(untrack(() => me.default_currency ?? ''));
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	// With one car there is nothing to choose: it is the default by itself.
	const options = $derived([
		{ value: '', label: m.defaults_car_none() },
		...(cars ?? []).map((car) => ({
			value: car.id,
			label:
				car.role === 'owner'
					? car.name
					: `${car.name} (${m.car_shared_by({ name: car.owner_display_name })})`
		}))
	]);
	const choice = $derived((cars?.length ?? 0) > 1);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		message = notice = '';
		errors = {};
		try {
			const saved = await api.updateCarDefaults({
				...(choice ? { default_car_id: carId || null } : {}),
				default_currency: currency.trim().toUpperCase() || null
			});
			carId = saved.default_car_id ?? '';
			currency = saved.default_currency ?? '';
			notice = m.password_login_saved();
			await invalidateAll();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			errors = fieldErrors(failure);
			message = failureMessage(failure);
			// The chosen car is gone: offer the ones there are.
			if (errors.default_car_id) await invalidateAll();
		} finally {
			busy = false;
		}
	}
</script>

<form onsubmit={save}>
	<ListGroup header={m.cars_title()}>
		{#if choice}
			<Cell>
				<SelectField
					label={m.defaults_car()}
					{options}
					bind:value={carId}
					hint={m.defaults_car_hint()}
					error={error('default_car_id')}
				/>
			</Cell>
		{:else}
			<Cell
				label={m.defaults_car()}
				value={cars === null ? m.defaults_car_unknown() : (cars[0]?.name ?? m.car_none())}
			/>
		{/if}
		<Cell>
			<CurrencyField
				label={m.defaults_currency()}
				bind:value={currency}
				hint={m.defaults_currency_hint({ currency: me.instance_currency })}
				error={error('default_currency')}
			/>
		</Cell>
	</ListGroup>
	{#if notice}<Notice tone="info">{notice}</Notice>{/if}
	{#if message}<Notice>{message}</Notice>{/if}
	<div class="actions">
		<Button type="submit" disabled={busy}>{m.defaults_save()}</Button>
	</div>
</form>
