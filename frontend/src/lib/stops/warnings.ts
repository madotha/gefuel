import type { Vehicle, VehicleSummary } from '#lib/api/client.ts';
import {
	compare,
	compareInstants,
	dec,
	formatDecimal,
	isPositive,
	mul,
	parseDecimal,
	per100Km,
	sub,
	type Decimal
} from '#lib/calc/index.ts';
import { amountText } from '#lib/number.ts';
import { currencyOf, odometerOf, preview, withOffset, type StopValues } from './form.ts';

/** Something unusual that may still be right. Numbers are decimal strings for the text. */
export type StopWarning =
	| { kind: 'tank'; litres: string; tank: string }
	| { kind: 'price'; price: string; last: string; currency: string }
	| { kind: 'jump'; km: string }
	| { kind: 'same' }
	| { kind: 'consumption'; value: string };

const JUMP_KM = dec('1500');
const HIGHEST = dec('30');
const PRICE_LOW = dec('0.75');
const PRICE_HIGH = dec('1.25');
const ABOVE_AVERAGE = dec('1.5');
const ENOUGH_SEGMENTS = 3;

/** L/100 km below this is unusual; motorbikes and mopeds use less. */
function lowest(vehicle: Vehicle): Decimal {
	return dec(['motorbike', 'moped'].includes(vehicle.vehicle_type) ? '1' : '2');
}

export interface OdometerHint {
	/** The latest known reading before the form's time. */
	last: string;
	/** Typed minus last; null while nothing readable is typed. */
	difference: Decimal | null;
}

/** The last reading, only while the form's time is after that stop. */
export function odometerHint(
	values: StopValues,
	summary: VehicleSummary | null
): OdometerHint | null {
	const last = summary?.last_odometer;
	const at = withOffset(values.occurred_at);
	if (!last || at === null || compareInstants(at, last.occurred_at) <= 0) return null;
	const typed = odometerOf(values);
	return { last: last.odometer_km, difference: typed && sub(typed, dec(last.odometer_km)) };
}

/**
 * What to check before saving; never a reason to refuse. Compared only with stops before the form's time. The
 * consumption is known here only when the last stop was a full one with a reading: after partial fills the server alone
 * has all the litres.
 */
export function stopWarnings(
	values: StopValues,
	vehicle: Vehicle,
	summary: VehicleSummary | null
): StopWarning[] {
	const warnings: StopWarning[] = [];
	const text = amountText(values.volume_l);
	const litres = text === null ? null : parseDecimal(text);
	const tank = vehicle.tank_capacity_l ? dec(vehicle.tank_capacity_l) : null;
	if (litres && tank && compare(litres, tank) > 0) {
		warnings.push({ kind: 'tank', litres: formatDecimal(litres), tank: formatDecimal(tank) });
	}

	const last = summary?.last_stop;
	const at = withOffset(values.occurred_at);
	const afterLast = last && at !== null && compareInstants(at, last.occurred_at) > 0;
	const calculated = preview(values, vehicle.currency);
	if (afterLast && calculated && last.currency === currencyOf(values)) {
		const price = dec(calculated.pricePerL);
		const before = dec(last.pump_price_per_l);
		if (compare(price, mul(before, PRICE_LOW)) < 0 || compare(price, mul(before, PRICE_HIGH)) > 0) {
			warnings.push({
				kind: 'price',
				price: calculated.pricePerL,
				last: last.pump_price_per_l,
				currency: last.currency
			});
		}
	}

	const difference = odometerHint(values, summary)?.difference;
	if (difference?.units === 0n) warnings.push({ kind: 'same' });
	if (difference && compare(difference, JUMP_KM) > 0) {
		warnings.push({ kind: 'jump', km: formatDecimal(difference) });
	}

	const measurable =
		afterLast &&
		last.is_full &&
		last.odometer_km != null &&
		values.is_full &&
		!values.missed_previous;
	if (measurable && litres && difference && isPositive(difference)) {
		const value = per100Km(litres, difference);
		const { segment_count, l_per_100km } = summary.averages;
		const average = segment_count >= ENOUGH_SEGMENTS && l_per_100km ? dec(l_per_100km) : null;
		if (
			value &&
			(compare(value, lowest(vehicle)) < 0 ||
				compare(value, HIGHEST) > 0 ||
				(average && compare(value, mul(average, ABOVE_AVERAGE)) > 0))
		) {
			warnings.push({ kind: 'consumption', value: formatDecimal(value) });
		}
	}
	return warnings;
}
