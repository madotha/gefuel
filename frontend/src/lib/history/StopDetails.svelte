<script lang="ts">
	import type { FuelStop, Vehicle } from '#lib/api/client.ts';
	import { formatDate, formatNumber, formatWallTime } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import type { WaitingStop } from '#lib/offline/provisional.ts';
	import { localDate } from '#lib/stops/form.ts';
	import { KnownStops } from '#lib/stops/known.svelte.ts';
	import { gapText, storedGap } from '#lib/stops/gap.ts';
	import { apartText, doubtQuestion, kilometres, knownTrips } from '#lib/stops/trips.ts';
	import { Button, Cell, HeroCard, InfoCard, ListGroup } from '#lib/ui/index.ts';
	import { fuelName } from '#lib/vehicles/vehicles.ts';
	import {
		isFreeFuel,
		paidOf,
		formatConsumption,
		formatDay,
		formatExact,
		formatLitres,
		noConsumption,
		priceSteps
	} from './stops.ts';

	interface Props {
		stop: FuelStop;
		vehicle: Pick<Vehicle, 'name' | 'currency'> & Partial<Pick<Vehicle, 'id' | 'tank_capacity_l'>>;
		/** The stop waits on this device: what the numbers of this device can say. */
		waiting?: WaitingStop;
		/** Marks the stop as "a stop before this one is missing". Left out for whoever may only read. */
		onmark?: () => void;
		/** The resolved address of all stops at its station. Left out where the history shows another vehicle. */
		stationHref?: string;
		/** Something is being sent. */
		busy?: boolean;
	}

	let { stop, vehicle, waiting, onmark, stationHref, busy = false }: Props = $props();

	const reason = $derived(
		// What a refused stop holds may be wrong: no conclusions from it.
		waiting?.entry.state === 'refused'
			? null
			: waiting && !waiting.measured && stop.is_full && stop.odometer_km
				? { text: m.waiting_consumption_later() }
				: noConsumption(stop)
	);
	const consumptionHint = $derived(waiting ? m.waiting_provisional() : m.detail_calculated());
	const foreign = $derived(stop.currency !== vehicle.currency);
	const money = (value: string) => `${formatExact(value)} ${stop.currency}`;
	// Like the consumption: nothing is concluded from a refused stop.
	const steps = $derived(waiting?.entry.state === 'refused' ? [] : priceSteps(stop));
	const calculated = (yes: boolean) => (yes ? m.detail_calculated() : undefined);
	// Trip meters and usual numbers are compared with the stops before, from the server; of a waiting stop only once it is there.
	const known = new KnownStops();
	const hasTrip = $derived(stop.trip_a_km != null || stop.trip_b_km != null);
	const comparable = $derived(hasTrip || (stop.odometer_km != null && !stop.missed_previous));
	const comparedOn = $derived(comparable && !waiting ? vehicle.id : undefined);
	const stopId = $derived(stop.id);
	const until = $derived(stop.occurred_at);
	$effect(() => {
		if (comparedOn === undefined) return;
		return known.load(comparedOn, { id: stopId, until });
	});
	const trips = $derived(comparedOn === undefined ? null : knownTrips(stop, known.of(comparedOn)));
	const way = $derived(trips?.a);
	/** What suggests that a stop before is not logged, by the same rule as in the form. */
	const missing = $derived.by(() => {
		if (comparedOn === undefined || stop.missed_previous) return null;
		if (way)
			return way.doubt === 'missing' && !way.marked ? apartText(way.doubt, way.difference) : null;
		const gap = storedGap(stop, known.of(comparedOn), vehicle.tank_capacity_l);
		return gap && gapText(gap);
	});
	// The last change matters only when it was on another day than the entry.
	const day = (instant: string) => localDate(new Date(instant));
	const logged = $derived.by(() => {
		const [created, changed] = [day(stop.created_at), day(stop.updated_at)];
		return created === changed
			? m.detail_logged({ date: formatDate(created) })
			: m.detail_logged_changed({ created: formatDate(created), changed: formatDate(changed) });
	});
</script>

<HeroCard
	icon="fuel"
	title={m.stop_paid()}
	meta={formatDay(stop.local_date)}
	value={paidOf(stop).amount}
	unit={paidOf(stop).currency}
	stats={[
		{ label: m.stop_litres(), value: formatLitres(stop.volume_l), unit: m.unit_litre() },
		{
			label: m.detail_price_per_l(),
			value: isFreeFuel(stop) ? '–' : formatExact(stop.paid_price_per_l),
			unit: isFreeFuel(stop) ? undefined : `${stop.currency}/${m.unit_litre()}`
		},
		...(stop.consumption.l_per_100km
			? [
					{
						label: waiting ? m.waiting_consumption() : m.detail_consumption(),
						value: formatConsumption(stop.consumption.l_per_100km),
						unit: 'L/100'
					}
				]
			: [])
	]}
/>
{#if reason}
	<div class="reason">
		<InfoCard icon="drop" title={m.detail_no_consumption()} text={reason.text} />
	</div>
{/if}

<ListGroup header={m.detail_section_fill()}>
	<Cell label={m.stop_date()} value={formatWallTime(stop.occurred_at)} />
	<Cell label={m.detail_vehicle()} value={vehicle.name} />
	<Cell
		label={m.stop_odometer()}
		value={stop.odometer_km ? `${formatNumber(stop.odometer_km)} km` : m.detail_unknown()}
	/>
	<Cell label={m.stop_litres()} value={`${formatLitres(stop.volume_l)} ${m.unit_litre()}`} />
	<Cell label={m.detail_fill()} value={stop.is_full ? m.stop_full() : m.detail_partial()} />
	{#if stop.missed_previous}
		<Cell label={m.detail_missed_label()} value={m.detail_missed_value()} />
	{/if}
	{#if stop.consumption.l_per_100km}
		<Cell
			label={m.detail_consumption()}
			hint={consumptionHint}
			value={`${formatConsumption(stop.consumption.l_per_100km)} L/100 km`}
		/>
	{/if}
	{#if stop.fuel_type}
		<Cell label={m.vehicle_fuel_type()} value={fuelName(stop.fuel_type, stop.fuel_type_other)} />
	{/if}
</ListGroup>

{#if missing}
	<div class="missing">
		<p>{missing} {m.trip_ask_missing()}</p>
		{#if onmark}
			<Button variant="plain" disabled={busy} onclick={onmark}>{m.stop_trip_mark()}</Button>
		{/if}
	</div>
{/if}

{#if hasTrip}
	<ListGroup header={m.detail_section_distance()}>
		{#if stop.trip_a_km}
			<Cell label={m.stop_trip_a()} value={`${formatNumber(stop.trip_a_km)} km`} />
		{/if}
		{#if way}
			<Cell
				label={m.detail_distance()}
				hint={m.detail_calculated()}
				value={`${kilometres(way.distance)} km`}
			/>
			<Cell
				label={m.detail_trip_apart()}
				hint={!way.doubt
					? m.detail_trip_match()
					: way.marked
						? m.stop_missed()
						: missing
							? undefined
							: doubtQuestion(way.doubt)}
				value={`${kilometres(way.difference)} km`}
			/>
		{/if}
		{#if stop.trip_b_km}
			<Cell
				label={m.stop_trip_b()}
				hint={trips?.b ? m.detail_trip_since({ km: kilometres(trips.b.increase) }) : undefined}
				value={`${formatNumber(stop.trip_b_km)} km`}
			/>
		{/if}
	</ListGroup>
{/if}

<ListGroup header={m.detail_section_price()}>
	{#if stop.coupon_per_l}
		<Cell
			label={m.detail_pump_total()}
			hint={calculated(stop.price_entry === 'unit')}
			value={money(stop.pump_total)}
		/>
	{/if}
	<Cell
		label={m.detail_pump_price()}
		hint={calculated(stop.price_entry === 'total')}
		value={isFreeFuel(stop) ? m.stop_free() : money(stop.pump_price_per_l)}
	/>
	{#if stop.coupon_per_l}
		<Cell
			label={m.stop_coupon_per_l()}
			value={`${formatNumber(stop.coupon_per_l)} ${stop.currency}`}
		/>
	{/if}
	{#each steps as { label, hint, amount } (label)}
		<Cell {label} {hint} value={`${amount} ${stop.currency}`} />
	{/each}
	<Cell
		label={m.stop_total()}
		hint={stop.paid_entry === 'typed'
			? m.detail_typed_receipt()
			: calculated(stop.price_entry === 'unit')}
		value={money(stop.paid_total)}
	/>
	{#if stop.paid_price_per_l !== stop.pump_price_per_l}
		<Cell
			label={m.detail_paid_per_l()}
			hint={m.detail_calculated()}
			value={money(stop.paid_price_per_l)}
		/>
	{/if}
	{#if foreign && waiting && !waiting.rated}
		<Cell label={m.detail_rate()} value={m.waiting_rate_later()} />
	{:else if foreign}
		<Cell
			label={m.detail_rate()}
			hint={stop.fx_source === 'ecb' && stop.fx_rate_date
				? m.detail_rate_ecb({ date: formatDate(stop.fx_rate_date) })
				: m.detail_rate_manual()}
			value={m.detail_rate_value({
				from: stop.currency,
				rate: formatNumber(stop.fx_rate),
				to: vehicle.currency
			})}
		/>
		<Cell
			label={m.detail_paid_in({ currency: vehicle.currency })}
			hint={m.detail_calculated()}
			value={`${formatExact(stop.paid_total_vehicle)} ${vehicle.currency}`}
		/>
	{/if}
</ListGroup>

{#if stop.station_name || stop.station_lat || stop.tags.length > 0 || stop.note}
	<ListGroup header={m.detail_section_more()}>
		{#if stop.station_name}
			<Cell
				label={m.stop_station()}
				hint={stationHref && m.station_stops_here()}
				value={stop.station_name}
				href={stationHref}
			/>
		{/if}
		{#if stop.station_lat && stop.station_lon}
			<Cell
				label={m.detail_position()}
				value={`${formatNumber(stop.station_lat)} / ${formatNumber(stop.station_lon)}`}
			/>
		{/if}
		{#if stop.tags.length > 0}
			<Cell label={m.stop_tags()} value={stop.tags.join(', ')} />
		{/if}
		{#if stop.note}
			<Cell label={m.stop_note()}><span class="note">{stop.note}</span></Cell>
		{/if}
	</ListGroup>
{/if}
<p>{logged}</p>

<style>
	.reason {
		margin-top: var(--space-3);
	}
	.missing {
		margin-top: calc(-1 * var(--space-2));
	}
	/* The text of the button stands below the text of the line. */
	.missing > :global(button) {
		margin-inline-start: calc(-1 * var(--space-3));
	}
	.note {
		flex: 1 0 100%;
		min-width: 0;
		color: var(--text-secondary);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	p {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
