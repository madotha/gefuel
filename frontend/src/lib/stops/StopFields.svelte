<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { Vehicle, VehicleSummary } from '#lib/api/client.ts';
	import { compare, dec, formatDecimal } from '#lib/calc/index.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import {
		Cell,
		Disclosure,
		ListGroup,
		Notice,
		NumberInput,
		SegmentedControl,
		SelectField,
		SwitchRow,
		TextArea,
		TextField
	} from '#lib/ui/index.ts';
	import CurrencyField from '#lib/vehicles/CurrencyField.svelte';
	import { fuelName, fuelTypes } from '#lib/vehicles/vehicles.ts';
	import { warningText } from './answers.ts';
	import { couponStart, currencyOf, type StopValues } from './form.ts';
	import type { Nearby } from './nearby.svelte.ts';
	import type { KeptRate } from './rate.ts';
	import RateField from './RateField.svelte';
	import StationField from './StationField.svelte';
	import { odometerHint, type StopWarning } from './warnings.ts';

	interface Props {
		values: StopValues;
		/** Field to text, see answers.ts. */
		errors: Record<string, string>;
		warnings: StopWarning[];
		vehicle: Pick<Vehicle, 'id' | 'currency' | 'fuel_type' | 'fuel_type_other'>;
		/** For the hints; the form works without it. */
		summary: VehicleSummary | null;
		/** The optional fields are unfolded. */
		moreOpen: boolean;
		/** Cells below the station's name (editing: its coordinates). */
		station?: Snippet;
		/** The search for stations nearby, for a new stop. */
		nearby?: Nearby;
		/** Editing: the stored stop, whose rate stays unless another one is asked for. */
		keptRate?: KeptRate | null;
	}

	let {
		values = $bindable(),
		errors,
		warnings,
		vehicle,
		summary,
		moreOpen = $bindable(),
		station,
		nearby,
		keptRate = null
	}: Props = $props();

	const currency = $derived(currencyOf(values) || vehicle.currency);
	const foreign = $derived(currency !== vehicle.currency);
	const hint = $derived(odometerHint(values, summary));

	const difference = $derived.by(() => {
		const km = hint?.difference;
		if (!km || km.units === 0n) return undefined;
		return compare(km, dec('0')) > 0
			? m.stop_odometer_more({ km: formatNumber(formatDecimal(km)) })
			: m.stop_odometer_less({ km: formatNumber(formatDecimal({ ...km, units: -km.units })) });
	});

	const fuels = $derived([
		{
			value: '',
			label: m.stop_fuel_type_vehicle({
				fuel: fuelName(vehicle.fuel_type, vehicle.fuel_type_other)
			})
		},
		...fuelTypes
			.filter((type) => ['other', values.fuel_type].includes(type) || type !== vehicle.fuel_type)
			.map((type) => ({ value: type, label: fuelName(type) }))
	]);

	function setCoupon(on: boolean) {
		values.coupon = on;
		if (on && values.coupon_per_l === '') values.coupon_per_l = couponStart(summary, currency);
	}
</script>

<ListGroup>
	<Cell>
		<NumberInput
			label={m.stop_litres()}
			unit={m.unit_litre()}
			decimals={3}
			bind:value={values.volume_l}
			error={errors.volume_l}
		/>
	</Cell>
	<Cell>
		<SegmentedControl
			label={m.stop_price_entry()}
			options={[
				{ value: 'total', label: m.stop_total() },
				{ value: 'unit', label: m.stop_price_per_l() }
			]}
			bind:value={values.price_entry}
		/>
	</Cell>
	<Cell>
		{#if values.price_entry === 'total'}
			<NumberInput
				label={m.stop_total()}
				unit={currency}
				decimals={currencyDecimals(currency)}
				bind:value={values.pump_total}
				error={errors.pump_total}
			/>
		{:else}
			<NumberInput
				label={m.stop_price_per_l()}
				unit="{currency}/{m.unit_litre()}"
				decimals={3}
				bind:value={values.pump_price_per_l}
				error={errors.pump_price_per_l}
			/>
		{/if}
	</Cell>
	{#if values.odometer_unknown}
		<Cell label={m.stop_odometer()} value={m.stop_odometer_none()} />
	{:else}
		<Cell>
			<NumberInput
				label={m.stop_odometer()}
				unit="km"
				mode="numeric"
				decimals={3}
				enterkeyhint="send"
				bind:value={values.odometer_km}
				hint={hint ? m.stop_odometer_last({ km: formatNumber(hint.last) }) : undefined}
				note={difference}
				error={errors.odometer_km}
			/>
		</Cell>
	{/if}
</ListGroup>

{#each warnings as warning (warning.kind)}
	<Notice tone="warning">{warningText(warning)}</Notice>
{/each}

<!-- Outside the fold: the stations used before are one tap away, and the field does not push the save button. -->
<ListGroup>
	<Cell>
		<StationField
			vehicleId={vehicle.id}
			bind:name={values.station_name}
			bind:lat={values.station_lat}
			bind:lon={values.station_lon}
			own={station !== undefined}
			{nearby}
			occurredAt={values.occurred_at}
			error={errors.station_name}
		/>
	</Cell>
	{@render station?.()}
</ListGroup>

<ListGroup>
	<Cell>
		<SwitchRow label={m.stop_full()} hint={m.stop_full_hint()} bind:checked={values.is_full} />
	</Cell>
	<Cell>
		<SwitchRow label={m.stop_coupon()} bind:checked={() => values.coupon, setCoupon} />
	</Cell>
	{#if values.coupon}
		<Cell>
			<NumberInput
				label={m.stop_coupon_per_l()}
				unit="{currency}/{m.unit_litre()}"
				decimals={4}
				enterkeyhint="done"
				bind:value={values.coupon_per_l}
				error={errors.coupon_per_l}
			/>
		</Cell>
	{/if}
	<Cell>
		<TextField
			label={m.stop_date()}
			type="datetime-local"
			min="1886-01-01T00:00"
			bind:value={values.occurred_at}
			error={errors.occurred_at}
		/>
	</Cell>
</ListGroup>

<Disclosure label={m.stop_more()} hint={m.stop_more_hint()} bind:open={moreOpen}>
	<ListGroup>
		<Cell>
			<CurrencyField
				label={m.stop_currency()}
				bind:value={values.currency}
				error={errors.currency}
			/>
		</Cell>
		{#if foreign}
			<Cell>
				<RateField
					bind:values
					vehicleCurrency={vehicle.currency}
					kept={keptRate}
					error={errors.fx_rate}
				/>
			</Cell>
		{/if}
		<Cell>
			<NumberInput
				label={m.stop_paid_typed()}
				unit={currency}
				decimals={currencyDecimals(currency)}
				enterkeyhint="done"
				bind:value={values.paid_total}
				hint={m.stop_paid_typed_hint()}
				error={errors.paid_total}
			/>
		</Cell>
	</ListGroup>
	<ListGroup>
		<Cell>
			<SwitchRow
				label={m.stop_odometer_unknown()}
				hint={m.stop_odometer_unknown_hint()}
				bind:checked={values.odometer_unknown}
			/>
		</Cell>
		<Cell>
			<SwitchRow
				label={m.stop_missed()}
				hint={m.stop_missed_hint()}
				bind:checked={values.missed_previous}
			/>
		</Cell>
	</ListGroup>
	<ListGroup>
		<Cell>
			<SelectField
				label={m.vehicle_fuel_type()}
				options={fuels}
				bind:value={values.fuel_type}
				error={errors.fuel_type}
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
					enterkeyhint="done"
					hint={m.vehicle_fuel_type_other_hint()}
					error={errors.fuel_type_other}
				/>
			</Cell>
		{/if}
		<Cell>
			<TextField
				label={m.stop_tags()}
				bind:value={values.tags}
				autocomplete="off"
				enterkeyhint="done"
				hint={m.stop_tags_hint()}
				error={errors.tags}
			/>
		</Cell>
		<Cell>
			<TextArea
				label={m.stop_note()}
				bind:value={values.note}
				maxlength={1000}
				error={errors.note}
			/>
		</Cell>
	</ListGroup>
</Disclosure>
