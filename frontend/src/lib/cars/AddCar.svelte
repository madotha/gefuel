<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, fieldErrors, redirectFor, type Car } from '#lib/api/client.ts';
	import { failureMessage, fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, Disclosure, ListGroup, Notice, SwitchRow } from '#lib/ui/index.ts';
	import CarFields from './CarFields.svelte';
	import { checkCar, emptyCar } from './form.ts';

	interface Props {
		/** Prefilled: the user's default currency, else the instance's. */
		currency: string;
		/** There is a car already, so the new one does not become the default car by itself. */
		askDefault?: boolean;
		/** The car is saved; the caller decides where to go. */
		onadded: (car: Car) => void | Promise<void>;
		/** More buttons next to "Add". */
		actions?: Snippet;
	}

	let { currency, askDefault = false, onadded, actions }: Props = $props();

	let values = $state(untrack(() => emptyCar(currency)));
	let plate = $state('');
	let makeDefault = $state(false);
	let moreOpen = $state(false);
	let busy = $state(false);
	let message = $state('');
	let errors = $state<Record<string, string>>({});
	// Saved, but its plate or the choice as default car was not: never create the car twice.
	let added = $state<Car | null>(null);

	function show(found: Record<string, string>) {
		errors = found;
		// A rejected field is never out of sight.
		if (Object.keys(found).some((field) => !['name', 'fuel_type', 'currency'].includes(field))) {
			moreOpen = true;
		}
	}

	/** Runs a step after the car exists; returns what is missing now, if anything. */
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
		const checked = checkCar(values);
		show(checked.errors ?? {});
		if (checked.errors) {
			message = m.error_check_fields();
			return;
		}
		busy = true;
		try {
			const car = await api.createCar(checked.body);
			const missing: string[] = [];
			if (plate.trim() !== '') {
				missing.push(await extra(m.car_plate(), () => api.addPlate(car.id, { plate })));
			}
			if (makeDefault) {
				missing.push(await extra(m.car_make_default(), () => api.setDefaultCar(car.id)));
			}
			const text = missing.filter(Boolean).join(' ');
			if (text) {
				added = car;
				message = m.car_added_partly({ name: car.name, missing: text });
			} else await onadded(car);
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
		<CarFields part="main" bind:values {errors} currencyHint={m.car_currency_new_hint()} />
		{#if askDefault}
			<ListGroup>
				<Cell>
					<SwitchRow
						label={m.car_make_default()}
						hint={m.car_make_default_hint()}
						bind:checked={makeDefault}
					/>
				</Cell>
			</ListGroup>
		{/if}
		<Disclosure label={m.car_more_optional()} hint={m.car_more_hint()} bind:open={moreOpen}>
			<CarFields part="more" bind:values bind:plate {errors} />
		</Disclosure>
		{#if message}<Notice>{message}</Notice>{/if}
		<div class="actions">
			<Button type="submit" disabled={busy}>{m.car_add()}</Button>
			{@render actions?.()}
		</div>
	</form>
{/if}
