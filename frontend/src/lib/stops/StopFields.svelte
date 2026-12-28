<script lang="ts">
	import type { Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import type { Vehicle, VehicleSummary } from '#lib/api/client.ts';
	import { compare, dec, formatDecimal } from '#lib/calc/index.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals, formatNumber } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import {
		Button,
		Cell,
		desktop,
		Disclosure,
		Icon,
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
	import { fieldKeys, moreHint, type FieldKey, type Place, type Places } from './fields.ts';
	import { couponStart, currencyOf, isFreeStop, preview, type StopValues } from './form.ts';
	import MissingStop from './MissingStop.svelte';
	import type { Nearby } from './nearby.svelte.ts';
	import { roundingOf } from './prices.ts';
	import type { KeptRate } from './rate.ts';
	import RateField from './RateField.svelte';
	import StationField from './StationField.svelte';
	import { apartText, doubtQuestion, kilometres, type TripComparison } from './trips.ts';
	import { odometerHint, type StopWarning } from './warnings.ts';

	interface Props {
		values: StopValues;
		/** Field to text, see answers.ts. */
		errors: Record<string, string>;
		warnings: StopWarning[];
		/** What suggests that a stop before is missing, without trip A; null: nothing. */
		missing?: string | null;
		vehicle: Pick<Vehicle, 'id' | 'currency' | 'fuel_type' | 'fuel_type_other'>;
		/** For the hints; the form works without it. */
		summary: VehicleSummary | null;
		/** Where the fields stand, for this user and these values. */
		places: Places;
		/** The trip meters against the odometer; null: not known. */
		trips: TripComparison | null;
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
		missing = null,
		vehicle,
		summary,
		places,
		trips,
		moreOpen = $bindable(),
		station,
		nearby,
		keptRate = null
	}: Props = $props();

	const free = $derived(isFreeStop(values));

	const a = $derived(trips?.a);
	const b = $derived(trips?.b);

	const cells: Record<FieldKey, Snippet> = {
		effective,
		trip_a: tripA,
		trip_b: tripB,
		station: stationName,
		coupon,
		date,
		currency: currencyAndRate,
		odometer_unknown: odometerUnknown,
		missed_previous: missedPrevious,
		fuel,
		tags,
		note
	};
	const tripKeys: FieldKey[] = ['trip_a', 'trip_b'];
	const otherKeys = fieldKeys.filter(
		(key) => !tripKeys.includes(key) && key !== 'station' && key !== 'effective'
	);
	/** Below "more details" what belongs together stands together, the currency before the amount in it. */
	const moreGroups: FieldKey[][] = [
		tripKeys,
		['station'],
		['coupon', 'date', 'currency', 'effective'],
		['odometer_unknown', 'missed_previous'],
		['fuel', 'tags', 'note']
	];
	const result = $derived(preview(values, vehicle.currency));
	/** Paid against the effective price, below the two. */
	const rounding = $derived.by(() => {
		if (!result?.paid || !result.effective) return undefined;
		const found = roundingOf(result.paid, result.effective, currency);
		if (found === null) return undefined;
		const text = found.small ? m.stop_rounding : m.stop_difference;
		return text({ amount: found.amount, currency });
	});
	/** The field stands in the form. */
	const at = (key: FieldKey) => places[key] === 'form';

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

{#snippet priceEntry()}
	<Cell>
		<SegmentedControl
			label={m.stop_price_entry()}
			quiet={desktop.current}
			options={[
				{ value: 'total', label: m.stop_total() },
				{ value: 'unit', label: m.stop_price_per_l() }
			]}
			bind:value={values.price_entry}
		/>
	</Cell>
{/snippet}

{#snippet tripA()}
	<Cell>
		<div class="trip">
			<NumberInput
				label={m.stop_trip_a()}
				unit="km"
				decimals={3}
				enterkeyhint={at('trip_a') ? (at('trip_b') ? 'next' : 'send') : 'done'}
				bind:value={values.trip_a_km}
				note={a && !a.doubt ? m.stop_trip_match({ km: kilometres(a.difference) }) : undefined}
				hint={a?.doubt && a.marked && !values.missed_previous
					? apartText(a.doubt, a.difference)
					: undefined}
				error={errors.trip_a_km}
			/>
			{#if a?.doubt && (values.missed_previous || !a.marked)}
				{#if a.doubt === 'missing'}
					<MissingStop
						text={apartText(a.doubt, a.difference)}
						bind:marked={values.missed_previous}
					/>
				{:else if values.missed_previous}
					<p role="status">{apartText(a.doubt, a.difference)}</p>
				{:else}
					<Notice tone="warning">
						{apartText(a.doubt, a.difference)}
						{doubtQuestion(a.doubt)}
					</Notice>
				{/if}
			{/if}
		</div>
	</Cell>
{/snippet}

{#snippet tripB()}
	<Cell>
		<NumberInput
			label={m.stop_trip_b()}
			unit="km"
			decimals={3}
			enterkeyhint={at('trip_b') ? 'send' : 'done'}
			bind:value={values.trip_b_km}
			note={b ? m.stop_trip_b_since({ km: kilometres(b.increase) }) : undefined}
			hint={b?.apart && !a?.doubt ? m.stop_trip_b_apart({ km: kilometres(b.apart) }) : undefined}
			error={errors.trip_b_km}
		/>
	</Cell>
{/snippet}

{#snippet stationName()}
	<Cell>
		<StationField
			vehicleId={vehicle.id}
			bind:name={values.station_name}
			bind:lat={values.station_lat}
			bind:lon={values.station_lon}
			bind:osmId={values.station_osm_id}
			own={station !== undefined}
			{nearby}
			occurredAt={values.occurred_at}
			error={errors.station_name}
		/>
	</Cell>
	{@render station?.()}
{/snippet}

{#snippet coupon()}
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
{/snippet}

{#snippet effective()}
	{#if values.price_entry === 'total'}
		<Cell>
			<div class="wide">
				<NumberInput
					label={m.stop_effective()}
					unit={currency}
					decimals={currencyDecimals(currency)}
					enterkeyhint={at('effective') ? 'next' : 'done'}
					bind:value={values.effective}
					hint={m.stop_effective_hint()}
					note={rounding}
					error={errors.effective}
				/>
			</div>
		</Cell>
	{:else}
		<Cell>
			<div class="wide">
				<NumberInput
					label={m.stop_total()}
					unit={currency}
					decimals={currencyDecimals(currency)}
					enterkeyhint={at('effective') ? 'next' : 'done'}
					bind:value={values.paid_total}
					hint={m.stop_paid_typed_hint()}
					error={errors.paid_total}
				/>
			</div>
		</Cell>
		<Cell
			label={m.stop_effective()}
			hint={rounding ?? m.detail_calculated()}
			value={result?.effective
				? `${formatDecimals(result.effective, currencyDecimals(currency))} ${currency}`
				: '–'}
		/>
	{/if}
{/snippet}

{#snippet date()}
	<Cell>
		<TextField
			label={m.stop_date()}
			type="datetime-local"
			min="1886-01-01T00:00"
			bind:value={values.occurred_at}
			error={errors.occurred_at}
		/>
	</Cell>
{/snippet}

{#snippet currencyAndRate()}
	<Cell>
		<CurrencyField label={m.stop_currency()} bind:value={values.currency} error={errors.currency} />
	</Cell>
	{#if foreign}
		<Cell>
			<RateField
				bind:values
				vehicleCurrency={vehicle.currency}
				day={values.occurred_at.slice(0, 10)}
				converted={(rate) => preview({ ...values, fx_rate: rate }, vehicle.currency)?.paidVehicle}
				kept={keptRate}
				error={errors.fx_rate}
			/>
		</Cell>
	{/if}
{/snippet}

{#snippet odometerUnknown()}
	<Cell>
		<SwitchRow
			label={m.stop_odometer_unknown()}
			hint={m.stop_odometer_unknown_hint()}
			bind:checked={values.odometer_unknown}
		/>
	</Cell>
{/snippet}

{#snippet missedPrevious()}
	<Cell>
		<SwitchRow
			label={m.stop_missed()}
			hint={m.stop_missed_hint()}
			bind:checked={values.missed_previous}
		/>
	</Cell>
{/snippet}

{#snippet fuel()}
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
{/snippet}

{#snippet tags()}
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
{/snippet}

{#snippet note()}
	<Cell>
		<TextArea label={m.stop_note()} bind:value={values.note} maxlength={1000} error={errors.note} />
	</Cell>
{/snippet}

<!-- Those of the fields that stand at this place, in this order. -->
{#snippet fieldsAt(place: Place, keys: FieldKey[])}
	{#each keys.filter((key) => places[key] === place) as key (key)}
		{@render cells[key]()}
	{/each}
{/snippet}

<div class="on-sheet numbers">
	<ListGroup>
		<!-- On the desktop before the first field: Tab then leads from the litres to the price. -->
		{#if desktop.current}{@render priceEntry()}{/if}
		<Cell>
			<NumberInput
				label={m.stop_litres()}
				unit={m.unit_litre()}
				decimals={3}
				bind:value={values.volume_l}
				error={errors.volume_l}
			/>
		</Cell>
		{#if !desktop.current}{@render priceEntry()}{/if}
		<Cell>
			{#if values.price_entry === 'total'}
				<NumberInput
					label={m.stop_total()}
					unit={currency}
					decimals={currencyDecimals(currency)}
					bind:value={values.paid}
					hint={free
						? m.stop_free_hint()
						: values.coupon
							? m.stop_paid_after_discount()
							: undefined}
					error={errors.paid}
				/>
			{:else}
				<NumberInput
					label={m.stop_price_per_l()}
					unit="{currency}/{m.unit_litre()}"
					decimals={3}
					bind:value={values.pump_price_per_l}
					hint={free ? m.stop_free_hint() : undefined}
					error={errors.pump_price_per_l}
				/>
			{/if}
		</Cell>
		{@render fieldsAt('form', ['effective'])}
		{#if values.odometer_unknown}
			<Cell label={m.stop_odometer()} value={m.stop_odometer_none()} />
		{:else}
			<Cell>
				<NumberInput
					label={m.stop_odometer()}
					unit="km"
					mode="numeric"
					decimals={3}
					enterkeyhint={at('trip_a') || at('trip_b') ? 'next' : 'send'}
					bind:value={values.odometer_km}
					hint={hint ? m.stop_odometer_last({ km: formatNumber(hint.last) }) : undefined}
					note={difference}
					error={errors.odometer_km}
				/>
			</Cell>
		{/if}
		{#if !desktop.current}{@render fieldsAt('form', tripKeys)}{/if}
	</ListGroup>
</div>
{#if desktop.current && tripKeys.some(at)}
	<div class="on-sheet numbers">
		<ListGroup>{@render fieldsAt('form', tripKeys)}</ListGroup>
	</div>
{/if}

{#if missing}
	<div class="missing">
		<MissingStop text={missing} bind:marked={values.missed_previous} />
	</div>
{/if}
{#each warnings as warning (warning.kind)}
	<Notice tone="warning">{warningText(warning)}</Notice>
{/each}

<!-- Outside the fold: the stations used before are one tap away, and the field does not push the save button. -->
{#if at('station')}
	<div class="on-sheet"><ListGroup>{@render stationName()}</ListGroup></div>
{/if}

<ListGroup>
	<Cell>
		<SwitchRow label={m.stop_full()} hint={m.stop_full_hint()} bind:checked={values.is_full} />
	</Cell>
	{@render fieldsAt(
		'form',
		desktop.current ? otherKeys.filter((key) => key !== 'date') : otherKeys
	)}
</ListGroup>
{#if desktop.current && at('date')}
	<div class="on-sheet"><ListGroup>{@render date()}</ListGroup></div>
{/if}

{#snippet adjust()}
	<Button variant="plain" href={resolve('/settings/fields')}>
		<Icon name="settings" size={20} />
		{m.fields_adjust()}
	</Button>
{/snippet}

{#if fieldKeys.some((key) => places[key] === 'more')}
	<Disclosure label={m.stop_more()} hint={moreHint(places)} bind:open={moreOpen}>
		{#each moreGroups as keys (keys[0])}
			{#if keys.some((key) => places[key] === 'more')}
				<ListGroup>{@render fieldsAt('more', keys)}</ListGroup>
			{/if}
		{/each}
		{@render adjust()}
	</Disclosure>
{:else}
	{@render adjust()}
{/if}

<style>
	.wide,
	.trip {
		flex: 1;
		min-width: 0;
	}
	.trip :global(.notice),
	.missing :global(.notice) {
		margin-block: var(--space-2);
	}
	.missing {
		margin-block: var(--space-4);
	}
	.trip p {
		margin-block: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	/* On the desktop these fields stand on the sheet itself, each with its own border and its label above it. */
	@media (min-width: 1100px) {
		.on-sheet :global(ul.card) {
			display: flex;
			flex-direction: column;
			gap: var(--space-3);
			overflow: visible;
			border-radius: 0;
			background: none;
			box-shadow: none;
		}
		.on-sheet :global(li::before) {
			display: none;
		}
		.on-sheet :global(li > .row) {
			min-height: 0;
			padding: 0;
		}
		.on-sheet :global(label) {
			font-weight: 600;
		}
		.numbers :global(ul.card) {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			align-items: start;
		}
		.numbers :global(li:is(:first-child, :last-child, :has(.wide), :has(.wide) + li)) {
			grid-column: 1 / -1;
		}
		.numbers :global(.field .row) {
			flex-direction: column;
			align-items: stretch;
			gap: var(--space-1);
		}
		.numbers :global(.field label) {
			min-height: 0;
			color: var(--text-secondary);
			font-size: var(--text-footnote);
		}
		.numbers :global(.field p) {
			margin-top: 0.375rem;
		}
		.numbers :global(.field .value) {
			flex: none;
			align-items: center;
			padding-inline-end: var(--space-3);
			border: 1px solid var(--field-border);
			border-radius: var(--radius-field);
			background: var(--field-bg);
		}
		.numbers :global(.field input) {
			padding-inline: var(--space-3) 0;
			font-size: 1.375rem;
			text-align: start;
		}
		.numbers :global(.field .value:has(input:focus-visible)) {
			outline: 3px solid var(--focus);
			outline-offset: 1px;
		}
		.numbers :global(.field input:focus-visible) {
			outline: none;
		}
		.numbers :global(.field .value:has(input[aria-invalid='true'])) {
			border-color: var(--danger);
			box-shadow: inset 0 0 0 1px var(--danger);
		}
		.numbers :global(.field .unit) {
			min-width: 0;
			white-space: nowrap;
		}
	}
</style>
