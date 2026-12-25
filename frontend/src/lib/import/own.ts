import type { CreateFuelStop, FuelType } from '#lib/api/client.ts';
import type { FieldKey } from './fields.ts';
import type { Cell } from './table.ts';

/** The columns of Gefuel's own CSV (`export.rs`): never moved or renamed, new ones only at the end. */
const COLUMNS = [
	'stop_id',
	'occurred_at',
	'odometer_km',
	'volume_l',
	'full_tank',
	'missed_previous_stop',
	'currency',
	'pump_total',
	'pump_price_per_l',
	'coupon_per_l',
	'paid_total',
	'price_entry',
	'paid_entry',
	'fx_rate_to_vehicle_currency',
	'fx_source',
	'fx_rate_date',
	'vehicle_currency',
	'paid_total_in_vehicle_currency',
	'fuel_type',
	'fuel_type_name',
	'station_name',
	'station_lat',
	'station_lon',
	'tags',
	'note',
	// Since 0.7.0.
	'trip_a_km',
	'trip_b_km'
] as const;
type OwnColumn = (typeof COLUMNS)[number];
const FIRST_EXPORT = 25;

const textOf = (cell: Cell | undefined): string =>
	cell?.kind === 'text' ? cell.text : cell?.kind === 'number' ? cell.value : '';

export const isOwnHeader = (row: readonly Cell[] | undefined): boolean =>
	row !== undefined &&
	COLUMNS.slice(0, FIRST_EXPORT).every((name, index) => textOf(row[index]) === name);

/** The export puts a `'` before a text that a spreadsheet would take for a formula. */
const unguarded = (text: string): string => (/^'[=+\-@\t\r]/.test(text) ? text.slice(1) : text);

/** `a\;b;c` are two tags. */
const tagsIn = (text: string): string[] =>
	[...text.matchAll(/((?:\\.|[^;\\])+)/gs)].map(([tag]) => tag.replace(/\\(.)/gs, '$1'));

export interface OwnRow {
	body: Omit<CreateFuelStop, 'id'>;
	/** The currency the rate leads to. */
	vehicleCurrency: string;
}

/** A line of the export as the request that would store it again. The rate it was stored with is kept. */
export function ownRow(cells: readonly Cell[], vehicleCurrency: string): OwnRow {
	const get = (name: OwnColumn): string => textOf(cells[COLUMNS.indexOf(name)]).trim();
	const text = (name: OwnColumn): string | null =>
		unguarded(textOf(cells[COLUMNS.indexOf(name)])) || null;
	const byTotal = get('price_entry') === 'total';
	const typed = get('paid_entry') === 'typed';
	const from = get('vehicle_currency');
	const currency = get('currency');
	const [lat, lon] = [get('station_lat'), get('station_lon')];
	return {
		vehicleCurrency: from,
		body: {
			occurred_at: get('occurred_at'),
			odometer_km: get('odometer_km') || null,
			volume_l: get('volume_l'),
			is_full: get('full_tank') !== 'false',
			missed_previous: get('missed_previous_stop') === 'true',
			currency,
			price_entry: byTotal ? 'total' : 'unit',
			pump_total: byTotal ? get('pump_total') : null,
			pump_price_per_l: byTotal ? null : get('pump_price_per_l'),
			coupon_per_l: get('coupon_per_l') || null,
			paid_entry: typed ? 'typed' : 'calculated',
			paid_total: typed ? get('paid_total') : null,
			// Into a vehicle with another currency the rate would be a wrong one.
			fx_rate:
				currency !== from && from === vehicleCurrency
					? get('fx_rate_to_vehicle_currency') || null
					: null,
			fuel_type: (get('fuel_type') || null) as FuelType | null,
			fuel_type_other: text('fuel_type_name'),
			station_name: text('station_name'),
			station_lat: lat && lon ? lat : null,
			station_lon: lat && lon ? lon : null,
			tags: tagsIn(text('tags') ?? ''),
			note: text('note'),
			trip_a_km: get('trip_a_km') || null,
			trip_b_km: get('trip_b_km') || null
		}
	};
}

/** The cell of a field as the export wrote it. */
export function ownValue(cells: readonly Cell[], field: FieldKey): string {
	const column = OWN_COLUMNS[field];
	const text = column ? textOf(cells[COLUMNS.indexOf(column)]) : '';
	return field === 'date' ? text.slice(0, 10) : text;
}

const OWN_COLUMNS: Partial<Record<FieldKey, OwnColumn>> = {
	date: 'occurred_at',
	odometer: 'odometer_km',
	trip_a: 'trip_a_km',
	trip_b: 'trip_b_km',
	volume: 'volume_l',
	price_per_l: 'pump_price_per_l',
	coupon_per_l: 'coupon_per_l',
	paid: 'paid_total',
	currency: 'currency',
	fx_rate: 'fx_rate_to_vehicle_currency',
	station: 'station_name',
	note: 'note'
};
