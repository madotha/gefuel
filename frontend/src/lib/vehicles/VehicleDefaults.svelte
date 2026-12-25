<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import {
		api,
		failureOf,
		fieldErrors,
		redirectFor,
		type Vehicle,
		type Me
	} from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, ListGroup, Notice, SelectField } from '#lib/ui/index.ts';
	import { activeVehicle, vehicleIcon } from './vehicles.ts';
	import CurrencyField from './CurrencyField.svelte';

	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
		/** Left out where the group around it says it. */
		title?: string;
	}

	let { me, vehicles, title }: Props = $props();

	// Chosen elsewhere meanwhile (the sidebar stands beside this form): saving must not turn it back.
	const current = $derived(me.default_vehicle_id ?? '');
	let vehicleId = $derived(current);
	let currency = $state(untrack(() => me.default_currency ?? ''));
	let busy = $state(false);
	let message = $state('');
	let notice = $state('');
	let errors = $state<Record<string, string>>({});

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);

	// With one vehicle there is nothing to choose: it is the default by itself.
	const options = $derived([
		{ value: '', label: m.defaults_vehicle_none() },
		...(vehicles ?? []).map((vehicle) => ({
			value: vehicle.id,
			label:
				vehicle.role === 'owner'
					? vehicle.name
					: `${vehicle.name} (${m.vehicle_shared_by({ name: vehicle.owner_display_name })})`
		}))
	]);
	const icon = $derived(vehicleIcon(activeVehicle(vehicles, vehicleId)?.vehicle_kind));
	const choice = $derived((vehicles?.length ?? 0) > 1);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		message = notice = '';
		errors = {};
		try {
			const saved = await api.updateVehicleDefaults({
				...(choice ? { default_vehicle_id: vehicleId || null } : {}),
				default_currency: currency.trim().toUpperCase() || null
			});
			vehicleId = saved.default_vehicle_id ?? '';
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
			// The chosen vehicle is gone: offer the ones there are.
			if (errors.default_vehicle_id) await invalidateAll();
		} finally {
			busy = false;
		}
	}
</script>

<form onsubmit={save}>
	<ListGroup header={title}>
		{#if choice}
			<Cell id="default-vehicle">
				<SelectField
					label={m.defaults_vehicle()}
					{options}
					{icon}
					bind:value={vehicleId}
					hint={m.defaults_vehicle_hint()}
					error={error('default_vehicle_id')}
				/>
			</Cell>
		{:else}
			<Cell
				id="default-vehicle"
				icon={vehicleIcon(vehicles?.[0]?.vehicle_kind)}
				label={m.defaults_vehicle()}
				value={vehicles === null
					? m.defaults_vehicle_unknown()
					: (vehicles[0]?.name ?? m.vehicle_none())}
			/>
		{/if}
		<Cell id="default-currency">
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

<style>
	/* The two fields side by side. */
	@media (min-width: 1100px) {
		form :global(ul) {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			align-items: start;
		}
		form :global(li::before) {
			display: none;
		}
	}
</style>
