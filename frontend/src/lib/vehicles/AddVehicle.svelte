<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Vehicle } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, Disclosure, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';
	import VehicleFields from './VehicleFields.svelte';
	import { checkVehicle, emptyVehicle } from './form.ts';
	import { stopLooking } from './looking.ts';

	interface Props {
		/** Prefilled: the user's default currency, else the instance's. */
		currency: string;
		/** There is a vehicle already, so the new one does not become the default vehicle by itself. */
		askDefault?: boolean;
		/** The vehicle is saved; the caller decides where to go. */
		onadded: (vehicle: Vehicle) => void | Promise<void>;
		/** More buttons next to "Add". */
		actions?: Snippet;
	}

	let { currency, askDefault = false, onadded, actions }: Props = $props();

	let values = $state(untrack(() => emptyVehicle(currency)));
	let plate = $state('');
	let makeDefault = $state(false);
	let moreOpen = $state(false);
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});
	// Saved, but its plate or the choice as default vehicle was not: never create the vehicle twice.
	let added = $state<Vehicle | null>(null);

	const mainFields = ['name', 'vehicle_kind', 'fuel_type', 'fuel_type_other', 'currency'];

	function show(found: Record<string, string>) {
		errors = found;
		// A rejected field is never out of sight.
		if (Object.keys(found).some((field) => !mainFields.includes(field))) {
			moreOpen = true;
		}
	}

	/** Runs a step after the vehicle exists; returns what is missing now, if anything. */
	async function extra(what: string, step: () => Promise<unknown>): Promise<string> {
		try {
			await step();
			return '';
		} catch (caught) {
			const failure = failureOf(caught);
			const [field, code] = Object.entries(fieldErrors(failure))[0] ?? [];
			const reason = field && code ? fieldMessage(field, code) : failureMessage(failure);
			return `${what}: ${reason}`;
		}
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (busy || added) return;
		message = '';
		const checked = checkVehicle(values);
		show(checked.errors ?? {});
		if (checked.errors) {
			message = m.error_check_fields();
			return;
		}
		busy = true;
		try {
			const vehicle = await api.createVehicle(checked.body);
			const missing: string[] = [];
			if (plate.trim() !== '') {
				missing.push(await extra(m.vehicle_plate(), () => api.addPlate(vehicle.id, { plate })));
			}
			if (makeDefault) {
				missing.push(
					await extra(m.vehicle_make_default(), () => api.setDefaultVehicle(vehicle.id))
				);
			}
			// It is the default vehicle now, and so the one the app shows.
			if (makeDefault || !askDefault) stopLooking();
			const text = missing.filter(Boolean).join(' ');
			if (text) {
				added = vehicle;
				message = m.vehicle_added_partly({ name: vehicle.name, missing: text });
			} else await onadded(vehicle);
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			show(fieldErrors(failure));
			message = failureMessage(failure);
		} finally {
			busy = false;
		}
	}
</script>

{#if added}
	<Notice tone="warning">{message}</Notice>
	<div class="actions">
		<Button onclick={() => added && onadded(added)}>{m.action_continue()}</Button>
	</div>
{:else}
	<form onsubmit={submit}>
		<VehicleFields part="main" bind:values {errors} currencyHint={m.vehicle_currency_new_hint()} />
		{#if askDefault}
			<ListGroup>
				<Cell>
					<SwitchRow
						label={m.vehicle_make_default()}
						hint={m.vehicle_make_default_hint()}
						bind:checked={makeDefault}
					/>
				</Cell>
			</ListGroup>
		{/if}
		<Disclosure label={m.vehicle_more_optional()} hint={m.vehicle_more_hint()} bind:open={moreOpen}>
			<VehicleFields part="more" bind:values bind:plate {errors} />
		</Disclosure>
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.vehicle_add()}</Button>
			{@render actions?.()}
		</div>
	</form>
{/if}
