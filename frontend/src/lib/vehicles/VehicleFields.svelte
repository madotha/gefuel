<script lang="ts">
	import { fieldMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup, SelectField, TextField } from '#lib/ui/index.ts';
	import { fuelName, fuelTypes, vehicleIcon, vehicleTypeName, vehicleTypes } from './vehicles.ts';
	import CurrencyField from './CurrencyField.svelte';
	import type { VehicleValues } from './form.ts';

	interface Props {
		values: VehicleValues;
		errors: Record<string, string>;
		/** The fields for a start, or the optional ones. */
		part: 'main' | 'more';
		currencyHint?: string;
		/** A first plate, only for a new vehicle. */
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
	const types = vehicleTypes.map((value) => ({ value, label: vehicleTypeName(value) }));
	const fuels = fuelTypes.map((value) => ({ value, label: fuelName(value) }));
</script>

{#if part === 'main'}
	<ListGroup>
		<Cell>
			<TextField
				label={m.vehicle_name()}
				bind:value={values.name}
				maxlength={100}
				autocomplete="off"
				hint={m.vehicle_name_hint()}
				error={error('name')}
				required
			/>
		</Cell>
		<Cell>
			<SelectField
				label={m.vehicle_type()}
				options={types}
				icon={vehicleIcon(values.vehicle_type)}
				bind:value={values.vehicle_type}
				error={error('vehicle_type')}
				required
			/>
		</Cell>
		<Cell>
			<SelectField
				label={m.vehicle_fuel_type()}
				options={fuels}
				placeholder={m.choose_placeholder()}
				bind:value={values.fuel_type}
				error={error('fuel_type')}
				required
			/>
		</Cell>
		{#if values.fuel_type === 'other'}
			<Cell>
				<TextField
					label={m.vehicle_fuel_type_other()}
					bind:value={values.fuel_type_other}
					maxlength={50}
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					hint={m.vehicle_fuel_type_other_hint()}
					error={error('fuel_type_other')}
				/>
			</Cell>
		{/if}
		<Cell>
			<CurrencyField
				label={m.vehicle_currency()}
				bind:value={values.currency}
				hint={currencyHint}
				error={error('currency')}
				required
			/>
		</Cell>
	</ListGroup>
{:else}
	<ListGroup header={plate === undefined ? m.vehicle_more() : undefined}>
		{#if plate !== undefined}
			<Cell>
				<TextField
					label={m.vehicle_plate()}
					bind:value={plate}
					maxlength={20}
					autocomplete="off"
					autocapitalize="characters"
					spellcheck="false"
					hint={m.vehicle_plate_more_hint()}
					error={error('plate')}
				/>
			</Cell>
		{/if}
		<Cell>
			<TextField
				label={m.vehicle_tank()}
				bind:value={values.tank_capacity_l}
				inputmode="decimal"
				autocomplete="off"
				error={error('tank_capacity_l')}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.vehicle_purchase_date()}
				type="date"
				min="1886-01-01"
				bind:value={values.purchase_date}
				error={error('purchase_date')}
			/>
		</Cell>
		<Cell>
			<TextField
				label={m.vehicle_purchase_odometer()}
				bind:value={values.purchase_odometer_km}
				inputmode="decimal"
				autocomplete="off"
				error={error('purchase_odometer_km')}
			/>
		</Cell>
	</ListGroup>
{/if}
