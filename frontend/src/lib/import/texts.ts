/** The words of the import: fields, what is wrong with a file or a row, and what the person decided about it. */
import { fieldMessage } from '#lib/api/messages.ts';
import { rowsOf, usedSheets, type FileProblem, type Flow, type SheetFlow } from './flow.ts';
import { currencyDecimals } from '#lib/currency.ts';
import { decimalsOf, formatDate, formatDecimals, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { warningText } from '#lib/stops/answers.ts';
import { gapText } from '#lib/stops/gap.ts';
import { apartText } from '#lib/stops/trips.ts';
import type { Doubt } from './doubt.ts';
import { doubtKey } from './doubt.ts';
import type { FieldKey, Need } from './fields.ts';
import { namedUses } from './fields.ts';
import type { ColumnMatch, ColumnUse } from './match.ts';
import type { ImportRow, RowChange } from './rows.ts';
import type { Cell, ReadErrorCode } from './table.ts';

const uses: Record<ColumnUse, () => string> = {
	date: m.import_field_date,
	time: m.import_field_time,
	odometer: m.import_field_odometer,
	volume: m.import_field_volume,
	price_per_l: m.import_field_price,
	coupon_per_l: m.import_field_coupon,
	paid: m.import_field_paid,
	effective: m.stop_effective,
	pump_total: m.import_field_pump_total,
	coupon_total: m.import_field_coupon_total,
	trip_a: m.stop_trip_a,
	trip_b: m.stop_trip_b,
	currency: m.vehicle_currency,
	fx_rate: m.import_field_rate,
	full_tank: m.import_field_full,
	partial_fill: m.import_field_partial,
	missed_previous: m.import_field_missed,
	station: m.stop_station,
	fuel: m.vehicle_fuel_type,
	tags: m.stop_tags,
	note: m.stop_note,
	note_line: m.import_use_note_line,
	calculated: m.import_use_calculated,
	off: m.import_use_off
};

export const useName = (use: ColumnUse): string => uses[use]();

/** For the choice above a column: what is not taken over first, then the fields in the order of a form. */
export const useOptions = (): { value: ColumnUse; label: string }[] =>
	(['off', 'calculated', ...(Object.keys(uses) as ColumnUse[])] as ColumnUse[])
		.filter((use, i, all) => all.indexOf(use) === i)
		.map((value) => ({ value, label: useName(value) }));

export const needName: Record<Need, () => string> = {
	date: m.import_field_date,
	volume: m.import_field_volume,
	price: m.import_need_price,
	odometer: m.import_field_odometer
};

/** Why a column should be looked at. */
export function columnHint(header: string, { use, certain, by }: ColumnMatch): string {
	if (certain) return use === 'calculated' ? m.import_column_calculated() : '';
	if (by === null) return m.import_column_taken();
	const [named] = namedUses(header, 'fuel_stop');
	if (by === 'values' && named && named.use !== use) {
		return m.import_column_values_not_name({ name: useName(named.use), use: useName(use) });
	}
	return by === 'values' ? m.import_column_by_values() : m.import_column_by_name();
}

/** Texts of a file can be as long as somebody likes. */
const short = (text: string): string => (text.length > 80 ? `${text.slice(0, 79)}…` : text);

/** A cell as the file shows it, or nearly. */
export function cellText(cell: Cell | undefined): string {
	switch (cell?.kind) {
		case 'text':
			return short(cell.text);
		case 'number':
			return formatNumber(cell.value);
		case 'date':
			return [cell.date && formatDate(cell.date), cell.time?.slice(0, 5)]
				.filter(Boolean)
				.join(', ');
		case 'no_result':
			return m.import_no_result();
	}
	return '';
}

export function readErrorText(code: ReadErrorCode, size = ''): string {
	switch (code) {
		case 'too_big':
			return m.import_error_too_big({ size });
		case 'empty':
			return m.import_error_empty();
		case 'xls':
		case 'numbers':
			return m.import_error_format();
		case 'unsupported':
			return m.import_error_unsupported();
		case 'protected':
			return m.import_error_protected();
		case 'csv_quotes':
			return m.import_error_quotes();
		case 'too_much_content':
		case 'too_many_entries':
		case 'too_many_sheets':
		case 'too_many_rows':
		case 'too_many_columns':
			return m.import_error_too_much();
		case 'too_slow':
			return m.import_error_too_slow();
		case 'damaged':
		case 'forbidden_xml':
			return m.import_error_damaged();
		case 'failed':
			return m.import_error_failed();
	}
}

export const problemText = (problem: FileProblem): string =>
	({
		imperial: m.import_error_imperial,
		too_large: m.import_error_too_much,
		nothing: m.import_error_empty
	})[problem]();

const km = (value: string | undefined): string => formatNumber(value ?? '0');
const money = (value: string, currency: string): string =>
	formatDecimals(value, Math.max(currencyDecimals(currency), decimalsOf(value)));

export function doubtTitle({ code, field, values, warning }: Doubt): string {
	const name = field === null ? m.import_row_value() : useName(field);
	switch (code) {
		case 'missing':
			return m.import_doubt_missing({ field: name });
		case 'unreadable':
			return m.import_doubt_unreadable({ field: name });
		case 'no_result':
			return m.import_doubt_no_result({ field: name });
		case 'out_of_range':
		case 'refused':
			return m.import_doubt_out_of_range({ field: name });
		case 'future':
			return m.import_doubt_future();
		case 'too_long':
			return m.import_doubt_too_long({ field: name });
		case 'unknown_currency':
			return m.import_doubt_unknown_currency();
		case 'odometer_order':
			return m.import_doubt_order();
		case 'rate_missing':
			return m.import_doubt_rate({ currency: values.currency });
		case 'other_currency':
			return m.import_doubt_other_currency();
		case 'decimals':
			return m.import_doubt_decimals({ field: name });
		case 'paid_below':
			return m.import_doubt_paid();
		case 'free':
			return m.import_doubt_free();
		case 'trip':
			return m.import_doubt_trip();
		case 'gap':
			return m.import_doubt_gap();
		case 'duplicate':
			return m.import_doubt_twice();
		case 'warning':
			switch (warning?.kind) {
				case 'tank':
					return m.import_warn_tank();
				case 'price':
					return m.import_warn_price();
				case 'jump':
					return m.import_warn_jump();
				case 'same':
					return m.import_warn_same();
				case 'paid':
					return m.import_doubt_paid();
				default:
					return m.import_warn_consumption();
			}
		case 'odometer_unknown':
		case 'odometer_added_up':
			return m.import_doubt_missing({ field: name });
	}
}

/** What is wrong with this row. */
export function doubtText(
	{ code, field, values, warning, gap, trip }: Doubt,
	row: ImportRow
): string {
	switch (code) {
		case 'missing':
			return m.import_text_missing();
		case 'unreadable':
		case 'unknown_currency':
			return m.import_text_unreadable({ text: short(values.text ?? '') });
		case 'no_result':
			return m.import_text_no_result();
		case 'out_of_range':
			return m.import_text_out_of_range();
		case 'refused':
			return fieldMessage(values.field, values.code);
		case 'future':
			return m.import_text_future();
		case 'too_long':
			return field === 'tags' ? m.import_text_tags() : m.import_text_too_long();
		case 'odometer_order':
			return orderText(values, row);
		case 'rate_missing':
			return m.import_text_rate({ currency: values.currency });
		case 'other_currency':
			return m.import_text_other_currency({ note: short(values.note), currency: values.currency });
		case 'decimals':
			return m.import_text_decimals({
				exact: formatDecimals(values.exact, decimalsOf(values.exact)),
				value: formatDecimals(values.value, decimalsOf(values.value))
			});
		case 'paid_below':
			return m.import_text_paid({
				paid: money(values.paid, values.currency),
				effective: money(values.effective, values.currency)
			});
		case 'free':
			return m.import_text_free();
		case 'trip':
			return trip?.doubt ? apartText(trip.doubt, trip.difference) : '';
		case 'gap':
			return gap ? gapText(gap) : '';
		case 'duplicate':
			return m.import_text_twice({ row: String(Number(values.row) + 1) });
		case 'warning':
			return warning ? warningText(warning) : '';
		case 'odometer_unknown':
		case 'odometer_added_up':
			return '';
	}
}

/** The neighbour the reading does not fit to: another row, or a stop in Gefuel. */
function orderText(values: Record<string, string>, row: ImportRow): string {
	const own = row.shown?.odometer_km ?? '0';
	const before = values.previous !== undefined && Number(values.previous) > Number(own);
	const name = before || values.next === undefined ? 'previous' : 'next';
	const other = km(values[name]);
	const at = values[`${name}_row`];
	return at === undefined
		? m.import_text_order_stored({
				km: km(own),
				other,
				date: formatDate((values[`${name}_at`] ?? '').slice(0, 10))
			})
		: m.import_text_order_row({ km: km(own), other, row: String(Number(at) + 1) });
}

/** What the person said about a row, in a few words. */
export function decisionText(change: RowChange): string {
	if (change.skip) return m.import_said_skip();
	const said: string[] = [];
	if (change.skip === false) said.push(m.import_said_anyway());
	if (change.missedPrevious) said.push(m.import_said_missed());
	if (change.foreign) said.push(m.import_said_foreign({ currency: change.foreign.currency }));
	for (const [field, value] of Object.entries(change.values ?? {})) {
		if (field === 'full_tank') continue;
		const name = useName(field as FieldKey);
		said.push(
			value.trim() === ''
				? m.import_said_emptied({ field: name })
				: m.import_said_value({ field: name, value: short(value) })
		);
	}
	if (said.length === 0) {
		const currency = change.accepted?.some(
			(key) => key === doubtKey({ code: 'other_currency', field: null })
		);
		said.push(currency ? m.import_said_currency() : m.import_said_accepted());
	}
	return said.join(', ');
}

/** The amount paid, for the row beside its neighbours. */
export const rowPaid = ({ shown, values }: ImportRow): string => {
	const text =
		shown?.paid_total ?? (values.price_entry === 'total' ? values.paid : values.paid_total);
	return text ? money(text, values.currency) : '';
};
export const rowDate = ({ values }: ImportRow): string =>
	values.occurred_at === '' ? '' : formatDate(values.occurred_at.slice(0, 10));
export const rowNumber = (value: string): string => (value === '' ? '' : formatNumber(value));
/** With two decimals, as spreadsheets show it: it is there to be compared. */
export const consumption = (value: string | null): string =>
	value === null ? '–' : formatDecimals(value, 2);
export const stops = (count: number): string =>
	count === 1 ? m.import_stops_one() : m.import_stops({ count: String(count) });

/** A sheet by its name; a file without names has one table. */
export const sheetName = ({ table }: Pick<SheetFlow, 'table'>): string =>
	table.name.trim() || m.import_table_unnamed();
export const sheetTitle = (sheet: Pick<SheetFlow, 'table'>): string =>
	sheet.table.name.trim() === ''
		? m.import_table_unnamed()
		: sheet.table.hidden
			? m.import_sheet_hidden({ name: sheetName(sheet) })
			: m.import_sheet({ name: sheetName(sheet) });

/** What was not read as a stop, so that nobody has to look for it. */
export function leftText(flow: Flow): string {
	const sheets = usedSheets(flow);
	const lines = sheets.flatMap((sheet) => {
		const { left, start } = rowsOf(sheet);
		const rows = (reason: string) =>
			left.filter((each) => each.reason === reason).map(({ row }) => row + 1);
		const list = (numbers: number[]) =>
			numbers.length > 6 ? `${numbers.slice(0, 6).join(', ')} …` : numbers.join(', ');
		const [totals, texts] = [rows('total'), [...rows('text'), ...rows('header')]];
		const parts = [
			...(totals.length > 0 ? [m.import_left_totals({ rows: list(totals) })] : []),
			...(texts.length > 0 ? [m.import_left_texts({ rows: list(texts) })] : []),
			...(start
				? [
						sheet.goal === 'new'
							? m.import_left_start({ row: String(start.row + 1) })
							: m.import_left_start_existing({ row: String(start.row + 1) })
					]
				: [])
		];
		if (parts.length === 0) return [];
		return [sheets.length > 1 ? `${sheetName(sheet)}: ${parts.join(' ')}` : parts.join(' ')];
	});
	return lines.length === 0 ? '' : `${m.import_left()} ${lines.join(' ')}`;
}
