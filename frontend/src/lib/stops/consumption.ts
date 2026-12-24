import {
	checkOdometerOrder,
	compareInstants,
	formatDecimal,
	isAnchor,
	isPositive,
	parseDecimal,
	stopConsumptions,
	type ConsumptionStop
} from '#lib/calc/index.ts';
import { amountText } from '#lib/number.ts';
import { odometerOf, withOffset, type StopValues } from './form.ts';

/** The vehicle's stops as far as they are known for sure. */
export interface Known {
	/** Without a gap from the oldest one here up to `until`. */
	stops: readonly ConsumptionStop[];
	/** Nothing is known about stops after this instant; null: these are the newest. */
	until: string | null;
	/** Stops that somebody made, but whose values are wrong (refused by the server). */
	unsure: readonly string[];
}

/** What is typed so far, as a stop of the vehicle; null as long as litres, odometer or time cannot be read. */
export function typedStop(
	values: StopValues,
	id: string,
	exactAt: string | null = null
): ConsumptionStop | null {
	const text = amountText(values.volume_l);
	const litres = text === null ? null : parseDecimal(text);
	const odometer = odometerOf(values);
	const at =
		exactAt?.slice(0, 16) === values.occurred_at ? exactAt : withOffset(values.occurred_at);
	if (litres === null || !isPositive(litres) || odometer === null || at === null) return null;
	return {
		id: id || 'typed',
		occurredAt: at,
		localDate: values.occurred_at.slice(0, 10),
		odometerKm: odometer,
		isFull: values.is_full,
		missedPrevious: values.missed_previous,
		volumeL: litres,
		// Only litres and kilometres are asked for here.
		paidTotalVehicle: litres
	};
}

/**
 * The consumption since the last full tank with what is typed so far (L/100 km), or null while it cannot be calculated.
 * Never a guess: also null when a stop in between may be missing.
 */
export function typedConsumption(
	values: StopValues,
	known: Known | null,
	id: string,
	exactAt: string | null = null
): string | null {
	if (known === null || !values.is_full || values.missed_previous) return null;
	const typed = typedStop(values, id, exactAt);
	if (typed === null) return null;
	const at = typed.occurredAt;
	if (known.until !== null && compareInstants(at, known.until) > 0) return null;

	const others = known.stops.filter((stop) => stop.id !== id);
	const before = others.filter(
		(stop) => isAnchor(stop) && compareInstants(stop.occurredAt, at) < 0
	);
	const between = (instant: string) =>
		compareInstants(instant, at) < 0 &&
		before.every((stop) => compareInstants(stop.occurredAt, instant) < 0);
	if (before.length === 0 || known.unsure.some(between)) return null;

	if (checkOdometerOrder(others, typed) !== null) return null;
	const found = stopConsumptions([...others, typed]).find((stop) => stop.id === typed.id);
	const consumption = found?.consumption ?? null;
	return consumption === null || consumption === 'void' ? null : formatDecimal(consumption);
}
