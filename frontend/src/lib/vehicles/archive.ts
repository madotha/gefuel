import type { ArchiveVehicle, Plan, Vehicle } from '#lib/api/client.ts';
import { fieldMessage } from '#lib/api/messages.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { amountText, decimalText, formatDate, formatDecimals, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { isEnded, planTitle } from '#lib/plans/plans.ts';

/** Archiving a vehicle: what is typed, and what the archive says about it. */

type Archived = NonNullable<Vehicle['archived']>;
export type ArchiveReason = Archived['reason'];

export interface ArchiveValues {
	reason: ArchiveReason;
	date: string;
	odometer_km: string;
	/** Kept while another reason is chosen, and sent only with `sold`. */
	sale_price: string;
}

const reasons: Record<
	ArchiveReason,
	{
		name: () => string;
		on: (inputs: { date: string }) => string;
		in: (inputs: { year: string }) => string;
	}
> = {
	sold: { name: m.archive_sold, on: m.archive_sold_on, in: m.archive_sold_in },
	scrapped: { name: m.archive_scrapped, on: m.archive_scrapped_on, in: m.archive_scrapped_in },
	other: { name: m.archive_other, on: m.archive_other_on, in: m.archive_other_in }
};
export const archiveReasons = Object.keys(reasons) as ArchiveReason[];
export const reasonName = (reason: ArchiveReason): string => reasons[reason].name();

/** "Archived: sold on 3 Dec 2026", at the top of the vehicle's page. */
export const archivedOn = ({ reason, date }: Archived): string =>
	reasons[reason].on({ date: formatDate(date) });

/** "Sold 2026", in the list, and whose it is when it is shared. */
export function archiveLine(vehicle: Vehicle): string {
	if (!vehicle.archived) return '';
	const { reason, date } = vehicle.archived;
	const line = reasons[reason].in({ year: date.slice(0, 4) });
	return vehicle.role === 'owner'
		? line
		: `${line} · ${m.vehicle_shared_by({ name: vehicle.owner_display_name })}`;
}

/** What was typed, for the screen; what was left empty has no row. */
export function archiveRows(vehicle: Vehicle): { label: string; value: string }[] {
	if (!vehicle.archived) return [];
	const { reason, date, odometer_km: km, sale_price: price } = vehicle.archived;
	const { currency } = vehicle;
	return [
		{ label: m.archive_reason(), value: reasonName(reason) },
		{ label: m.archive_date(), value: formatDate(date) },
		...(km ? [{ label: m.archive_odometer(), value: `${formatNumber(km)} km` }] : []),
		...(price
			? [
					{
						label: m.archive_price(),
						value: `${formatDecimals(price, currencyDecimals(currency))} ${currency}`
					}
				]
			: [])
	];
}

type Checked =
	| { body: Omit<ArchiveVehicle, 'version'>; errors: null }
	| { body: null; errors: Record<string, string> };

/** The body for the API, or the fields that cannot be sent. The server checks the rest. */
export function checkArchive(values: ArchiveValues): Checked {
	const errors: Record<string, string> = {};
	const { reason, date } = values;
	if (date === '') errors.date = 'required';
	const number = (field: 'odometer_km' | 'sale_price', read: typeof decimalText) => {
		if (values[field].trim() === '') return null;
		const text = read(values[field]);
		if (text === null) errors[field] = 'invalid_number';
		return text;
	};
	const odometer = number('odometer_km', decimalText);
	const price = reason === 'sold' ? number('sale_price', amountText) : null;
	if (Object.keys(errors).length > 0) return { body: null, errors };
	return { body: { reason, date, odometer_km: odometer, sale_price: price }, errors: null };
}

/** A hint next to the input that was refused. */
export function archiveFieldText(field: string, code: string): string {
	switch (`${field}:${code}`) {
		case 'date:required':
		case 'date:invalid':
			return m.cost_date_required();
		case 'date:out_of_range':
			return m.field_purchase_date_out_of_range();
		case 'date:before_last_stop':
			return m.archive_date_before_stop();
		case 'odometer_km:below_last_stop':
			return m.archive_odometer_below_stop();
		case 'odometer_km:invalid':
		case 'sale_price:invalid':
			return fieldMessage(field, 'invalid_number');
		case 'sale_price:out_of_range':
			return m.archive_price_range();
		case 'sale_price:not_allowed':
			return m.archive_price_only_sold();
	}
	return fieldMessage(field, code);
}

const NAMED = 3;

/** What is still open, by name: contracts first, for they go on costing money. Empty: nothing. */
export function openText(plans: readonly Plan[]): string {
	const open = plans.filter((plan) => !isEnded(plan) && plan.ended_at == null);
	if (open.length === 0) return '';
	const contracts = open.filter(({ kind }) => kind === 'contract');
	const names = [...contracts, ...open.filter(({ kind }) => kind !== 'contract')].map(planTitle);
	// "1 more" says less than the name.
	const shown = names.length === NAMED + 1 ? names : names.slice(0, NAMED);
	const rest = names.length - shown.length;
	const what = [...shown, ...(rest > 0 ? [m.archive_open_more({ count: String(rest) })] : [])];
	return (contracts.length > 0 ? m.archive_open_contracts : m.archive_open_dates)({
		what: what.join(', ')
	});
}
