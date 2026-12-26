import type { FuelStop, Vehicle, VehicleSummary } from '#lib/api/client.ts';
import {
	compareInstants,
	computePricing,
	convertToVehicle,
	dec,
	formatDecimal,
	isAnchor,
	stopConsumptions,
	type ConsumptionStop,
	type Decimal,
	type FullAtPurchase
} from '#lib/calc/index.ts';
import { currencyDecimals } from '#lib/currency.ts';
import type { SavedStops } from './cache.ts';
import type { OutboxEntry } from './store.ts';

/** A stop that waits, in the shape of a stored one so the same screens show it; everything calculated is provisional. */
export interface WaitingStop {
	entry: OutboxEntry;
	stop: FuelStop;
	/** The exchange rate is known: typed, or none is needed. Else the server finds it. */
	rated: boolean;
	/** `stop.consumption` can be relied on as far as this device knows. False: the stops before it are not here. */
	measured: boolean;
}

const padded = (value: Decimal, scale: number): string =>
	formatDecimal(
		value.scale >= scale
			? value
			: { units: value.units * 10n ** BigInt(scale - value.scale), scale }
	);

export const timelineOf = (
	stop: Pick<FuelStop, 'id' | 'occurred_at' | 'is_full' | 'volume_l'> & {
		odometer_km?: string | null;
		missed_previous?: boolean;
	}
): ConsumptionStop => ({
	id: stop.id,
	occurredAt: stop.occurred_at,
	localDate: stop.occurred_at.slice(0, 10),
	odometerKm: stop.odometer_km == null ? null : dec(stop.odometer_km),
	isFull: stop.is_full,
	missedPrevious: stop.missed_previous ?? false,
	volumeL: dec(stop.volume_l),
	// Only litres and kilometres are asked for here.
	paidTotalVehicle: dec('0')
});

/** The measuring point before the first stop: bought with a full tank and a known reading. null: there is none. */
export const purchaseOf = (
	vehicle:
		| Partial<Pick<Vehicle, 'purchase_full_tank' | 'purchase_date' | 'purchase_odometer_km'>>
		| undefined
): FullAtPurchase | null =>
	vehicle?.purchase_full_tank && vehicle.purchase_odometer_km != null
		? { date: vehicle.purchase_date ?? null, odometerKm: dec(vehicle.purchase_odometer_km) }
		: null;

/** The waiting stops of one vehicle, newest first, with what can be calculated from them and the stops known here. */
export function waitingStops(
	entries: readonly OutboxEntry[],
	known: Pick<SavedStops, 'stops' | 'more'> | null,
	purchase: FullAtPurchase | null = null
): WaitingStop[] {
	const stored = known?.stops ?? [];
	// A stop whose answer was lost can be in both lists.
	const typed = entries.filter(({ id }) => !stored.some((stop) => stop.id === id));
	const timeline = [
		...stored.map(timelineOf),
		...typed.map(({ body }) => timelineOf({ ...body, is_full: body.is_full ?? true }))
	];
	const consumptions = new Map(
		// With older stops elsewhere the first one here is not the first of the vehicle.
		stopConsumptions(timeline, known?.more === false ? purchase : null).map(
			({ id, consumption }) => [id, consumption]
		)
	);
	return [...entries]
		.sort((a, b) => compareInstants(b.body.occurred_at, a.body.occurred_at))
		.map((entry) => {
			const at = entry.body.occurred_at;
			// The way back to the last full tank must be here completely, or there is nothing before it at all.
			const anchored = timeline.some(
				(other) => isAnchor(other) && compareInstants(other.occurredAt, at) < 0
			);
			const measured = known !== null && (anchored || !known.more);
			const consumption = measured ? (consumptions.get(entry.id) ?? null) : null;
			return { entry, measured, ...asStored(entry, consumption) };
		});
}

/** A stop that is only a request so far, in the shape of a stored one. */
export function asStored(
	{ body, vehicle_currency, saved_at }: Pick<OutboxEntry, 'body' | 'vehicle_currency' | 'saved_at'>,
	consumption: Decimal | 'void' | null
): { stop: FuelStop; rated: boolean } {
	const currency = body.currency ?? vehicle_currency;
	const decimals = currencyDecimals(currency);
	const number = (value: string | null | undefined) => (value == null ? null : dec(value));
	const typedPaid = number(body.paid_total);
	const pricing = computePricing({
		volumeL: dec(body.volume_l),
		price:
			body.price_entry === 'total'
				? { kind: 'total', value: dec(body.pump_total ?? '0') }
				: { kind: 'unit', value: dec(body.pump_price_per_l ?? '0') },
		couponPerL: number(body.coupon_per_l),
		paid: typedPaid ? { kind: 'typed', value: typedPaid } : { kind: 'calculated' },
		currencyDecimals: decimals
	});
	// The form has checked it; if the rules have changed since, what was typed is still shown.
	const zero = dec('0');
	const price = pricing.ok
		? pricing.value
		: {
				pumpTotal: number(body.pump_total) ?? zero,
				pumpPricePerL: number(body.pump_price_per_l) ?? zero,
				paidTotal: typedPaid ?? number(body.pump_total) ?? zero,
				paidPricePerL: number(body.pump_price_per_l) ?? zero
			};
	const same = currency === vehicle_currency;
	const rate = same ? '1' : (body.fx_rate ?? null);
	const paid = padded(price.paidTotal, decimals);
	return {
		rated: rate !== null,
		stop: {
			id: body.id,
			occurred_at: body.occurred_at,
			local_date: body.occurred_at.slice(0, 10),
			odometer_km: body.odometer_km ?? null,
			trip_a_km: body.trip_a_km ?? null,
			trip_b_km: body.trip_b_km ?? null,
			is_full: body.is_full ?? true,
			missed_previous: body.missed_previous ?? false,
			volume_l: body.volume_l,
			price_entry: body.price_entry,
			pump_total: padded(price.pumpTotal, decimals),
			pump_price_per_l: padded(price.pumpPricePerL, 3),
			coupon_per_l: body.coupon_per_l ?? null,
			paid_entry: body.paid_entry ?? 'calculated',
			paid_total: paid,
			paid_price_per_l: padded(price.paidPricePerL, 3),
			currency,
			fx_rate: rate ?? '1',
			fx_source: same ? 'same' : 'manual',
			fx_rate_date: null,
			paid_total_vehicle:
				rate === null
					? paid
					: padded(
							convertToVehicle(price.paidTotal, dec(rate), currencyDecimals(vehicle_currency)),
							currencyDecimals(vehicle_currency)
						),
			fuel_type: body.fuel_type ?? null,
			fuel_type_other: body.fuel_type_other ?? null,
			station_name: body.station_name ?? null,
			station_lat: body.station_lat ?? null,
			station_lon: body.station_lon ?? null,
			station_osm_id: body.station_osm_id ?? null,
			tags: body.tags ?? [],
			note: body.note ?? null,
			consumption:
				consumption === null
					? { state: 'none', l_per_100km: null }
					: consumption === 'void'
						? { state: 'void', l_per_100km: null }
						: { state: 'known', l_per_100km: formatDecimal(consumption) },
			version: 0,
			created_at: saved_at,
			updated_at: saved_at
		}
	};
}

/** The stored entries (stops, and in the history costs) and the waiting stops in one list, newest first; both already are. */
export function mergeStops<T extends { id: string; occurred_at: string }>(
	stored: readonly T[],
	waiting: readonly WaitingStop[]
): (T | FuelStop)[] {
	const merged: (T | FuelStop)[] = [...stored];
	for (const { stop, entry } of waiting) {
		const twin = merged.findIndex(({ id }) => id === stop.id);
		if (twin !== -1) {
			// Stored already, and only its answer was lost. One that needs attention is shown as that.
			if (entry.state === 'refused') merged[twin] = stop;
			continue;
		}
		const place = merged.findIndex(
			(other) => compareInstants(other.occurred_at, stop.occurred_at) <= 0
		);
		merged.splice(place === -1 ? merged.length : place, 0, stop);
	}
	return merged;
}

/** The summary for the form's hints and warnings, as if the waiting stops were stored. */
export function withWaiting(
	summary: VehicleSummary | null,
	waiting: readonly WaitingStop[]
): VehicleSummary | null {
	// One that was refused may hold the very mistake; it is no measure for the next.
	const stops = waiting.filter(({ entry }) => entry.state === 'waiting').map(({ stop }) => stop);
	if (summary === null || stops.length === 0) return summary;
	const later = (stop: FuelStop, than: { occurred_at: string } | null | undefined) =>
		!than || compareInstants(stop.occurred_at, than.occurred_at) > 0;
	const read = stops.find((stop) => stop.odometer_km != null);
	return {
		...summary,
		last_stop: later(stops[0], summary.last_stop) ? stops[0] : summary.last_stop,
		last_odometer:
			read?.odometer_km != null && later(read, summary.last_odometer)
				? {
						stop_id: read.id,
						occurred_at: read.occurred_at,
						odometer_km: read.odometer_km
					}
				: summary.last_odometer
	};
}
