<script lang="ts">
	import { fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, SegmentedControl, TextField } from '#lib/ui/index.ts';
	import { fuelName, fuelTypes } from './cars.ts';
	import CurrencyField from './CurrencyField.svelte';
	import type { CarValues } from './form.ts';

	interface Props {
		values: CarValues;
		errors: Record<string, string>;
		/** The three needed fields, or the optional ones. */
		part: 'main' | 'more';
		currencyHint?: string;
		/** A first plate, only for a new car. */
		plate?: string;
	}

	let {
		values = $bindable(),
		errors,
		part,
		currencyHint,
		plate = $bindable(undefined)
	}: Props = $props();

	const error = (field: string) => (errors[field] ? fieldMessage(field, errors[field]) : undefined);
	const fuels = fuelTypes.map((value) => ({ value, label: fuelName(value) }));
</script>

{#if part === 'main'}
	<ListGroup>
		<Cell>
			<TextField
				label={m.car_name()}
				bind:value={values.name}
				maxlength={100}
				autocomplete="off"
				hint={m.car_name_hint()}
				error={error('name')}
				required
			/>
		</Cell>
		<Cell>
			<SegmentedControl
				label={m.car_fuel_type()}
				options={fuels}
				bind:value={values.fuel_type}
				error={error('fuel_type')}
			/>
		</Cell>
		<Cell>
			<CurrencyField
				label={m.car_currency()}
				bind:value={values.currency}
				hint={currencyHint}
				error={error('currency')}
				required
			/>
		</Cell>
	</ListGroup>
{:else}
	<ListGroup header={plate === undefined ? m.car_more() : undefined}>
		{#if plate !== undefined}
			<Cell>
				<TextField
					label={m.car_plate()}
					bind:value={plate}
					maxlength={20}
					autocomplete="off"
					autocapitalize="characters"
					spellcheck="false"
					hint={m.car_plate_more_hint()}
					error={error('plate')}
				/>
			</Cell>
		{/if}
		<Cell>
			<TextField
				label={m.car_tank()}
				bind:value={values.tank_capacity_l}
				inputmode="decimal"
				autocomplete="off"
				error={error('tank_capacity_l')}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.car_purchase_date()}
				type="date"
				min="1886-01-01"
				bind:value={values.purchase_date}
				error={error('purchase_date')}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.car_purchase_odometer()}
				bind:value={values.purchase_odometer_km}
				inputmode="decimal"
				autocomplete="off"
				error={error('purchase_odometer_km')}
			/>
		</Cell>
	</ListGroup>
{/if}
