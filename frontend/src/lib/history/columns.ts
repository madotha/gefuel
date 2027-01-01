import type { HistoryKind, Me } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/**
 * The columns of the history as a table, in their order. Each person chooses which ones stand there (in the account, the server has
 * the same IDs: `history_columns.rs`) and how wide they are (on the device, widths.ts). The day always stays: it names the row.
 */
export type ColumnId = NonNullable<Me['history_columns']>[number];
export type ColumnKey = 'day' | ColumnId;

export interface Column {
	key: ColumnKey;
	title: () => string;
	/** The least it takes, in px at normal text size, with its padding. */
	width: number;
	/** What one character of its longest text takes; 0: a longer text is cut, or takes its room from the station. */
	perCharacter: number;
	/** Numbers stand at the end, in digits of equal width. */
	end: boolean;
	/** Words of any length: they are cut at the column's width. */
	cut?: boolean;
	/** While nobody has chosen, when there is no room: 1 leaves first. Without it the column always stays. */
	leaves?: number;
}

const numbers = { perCharacter: 8.6, end: true } as const;
const words = { perCharacter: 0, end: false, cut: true } as const;

/** Every column there is. */
export const allColumns: readonly Column[] = [
	{ key: 'day', title: m.column_day, width: 104, perCharacter: 7, end: false },
	{ key: 'station', title: m.stop_station, width: 112, ...words, leaves: 3 },
	{ key: 'fuel_type', title: m.column_fuel, width: 84, perCharacter: 8, end: false },
	{ key: 'litres', title: m.stop_litres, width: 66, ...numbers },
	{ key: 'price', title: m.detail_price_per_l, width: 84, ...numbers, leaves: 2 },
	{ key: 'pump_price', title: m.column_pump_price, width: 108, ...numbers },
	{ key: 'discount', title: m.column_discount, width: 98, ...numbers },
	{ key: 'odometer', title: m.column_odometer, width: 86, ...numbers, leaves: 1 },
	{ key: 'trip', title: m.stop_trip_a, width: 76, ...numbers },
	{ key: 'consumption', title: m.detail_consumption, width: 118, perCharacter: 0, end: true },
	{ key: 'tags', title: m.stop_tags, width: 120, ...words },
	{ key: 'note', title: m.stop_note, width: 160, ...words },
	{ key: 'paid', title: m.stop_paid, width: 106, perCharacter: 9.6, end: true }
];

const standard: readonly ColumnKey[] = [
	'day',
	'station',
	'litres',
	'price',
	'odometer',
	'consumption',
	'paid'
];
/** What everybody sees who has not chosen. */
export const columns: readonly Column[] = allColumns.filter(({ key }) => standard.includes(key));

/** What the person chose, of the columns this app knows; `null`: nothing, the standard counts. */
export type Choice = readonly ColumnKey[] | null;

/** Whether the server keeps a choice: up to 0.21.0 it does not. */
export const keepsColumns = (me: Partial<Pick<Me, 'history_columns'>>): boolean =>
	me.history_columns !== undefined;

/** The choice with one column more or less, in the order of the table. */
export const chosenWith = (choice: Choice, key: ColumnId, on: boolean): ColumnId[] =>
	allColumns
		.map((column) => column.key)
		.filter((each) => each !== 'day')
		.filter((each) => (each === key ? on : (choice ?? standard).includes(each)));

/** Nothing of a fuel stop stands in them for a cost. */
const fuelOnly: readonly ColumnKey[] = [
	'fuel_type',
	'litres',
	'price',
	'pump_price',
	'discount',
	'trip'
];

/**
 * The columns of what is shown. With costs in the list the station's column says what an entry was, and the one of the consumption the
 * kind of a cost; for costs alone the columns that only fuel stops have are left out, and the kind stands there whatever was chosen.
 * Chosen columns never leave: where they do not fit, the table scrolls sideways.
 */
export function columnsFor(
	kind: HistoryKind,
	hasCosts: boolean,
	choice: Choice = null
): readonly Column[] {
	const costs = hasCosts && kind === 'costs';
	const wanted =
		choice === null
			? columns
			: allColumns
					.filter(
						({ key }) => key === 'day' || choice.includes(key) || (costs && key === 'consumption')
					)
					.map((column) => ({ ...column, leaves: undefined }));
	if (!hasCosts || kind === 'fuel') return wanted;
	const titles: Partial<Record<ColumnKey, () => string>> = {
		station: m.column_what,
		consumption: costs ? m.column_kind : m.column_consumption_or_kind
	};
	return wanted
		.filter(({ key }) => !costs || !fuelOnly.includes(key))
		.map((column) => ({
			...column,
			title: titles[column.key] ?? column.title,
			// What an entry was says more than its litres: with an icon before it, it needs the room, and it stays.
			...(column.key === 'station' ? { width: 150, leaves: undefined } : {}),
			...(column.key === 'litres' && choice === null ? { leaves: 3 } : {})
		}));
}

/** The column that takes the room the others leave: words before numbers, in the end the day. */
export const fillerOf = (shown: readonly Column[]): ColumnKey =>
	(['station', 'note', 'tags'] as const).find((key) =>
		shown.some((column) => column.key === key)
	) ?? 'day';

const PADDING = 20;
/** The number of characters of the longest text per column, so that large numbers are never cut. */
export type Longest = Partial<Record<ColumnKey, number>>;
/** The widths the person has chosen, in px at normal text size. */
export type Widths = Partial<Record<ColumnKey, number>>;

/** Nobody needs a wider one, and the table stays in reach. */
export const WIDEST = 480;

/** The least a column takes. */
export const leastWidth = (column: Column, longest: Longest = {}): number =>
	Math.max(column.width, (longest[column.key] ?? 0) * column.perCharacter + PADDING);

/** The width a column has, or at least has when it takes the room that is left. A chosen width never cuts a number. */
export const widthOf = (column: Column, longest: Longest = {}, widths: Widths = {}): number =>
	Math.max(leastWidth(column, longest), widths[column.key] ?? 0);

const sum = (shown: readonly Column[], longest: Longest, widths: Widths) =>
	shown.reduce((all, column) => all + widthOf(column, longest, widths), 0);

/** The columns that fit into `room` (px at normal text size): long numbers push a column out earlier, and so do wide columns. */
export function visibleColumns(
	room: number,
	longest: Longest = {},
	all: readonly Column[] = columns,
	widths: Widths = {}
): Column[] {
	const leaving = all
		.filter(({ leaves }) => leaves !== undefined)
		.sort((a, b) => (a.leaves ?? 0) - (b.leaves ?? 0));
	let shown = [...all];
	for (const next of leaving) {
		if (sum(shown, longest, widths) <= room) break;
		shown = shown.filter((column) => column !== next);
	}
	return shown;
}

/**
 * How wide a column can be made. Where columns leave, only as far as none has to: one that vanished under the pointer would be a
 * surprise. Chosen columns stay, and the table scrolls.
 */
export function mostWidth(
	column: Column,
	room: number,
	shown: readonly Column[],
	longest: Longest = {},
	widths: Widths = {}
): number {
	const now = widthOf(column, longest, widths);
	if (!shown.some(({ leaves }) => leaves !== undefined)) return Math.max(now, WIDEST);
	const left = Math.floor(room - sum(shown, longest, widths));
	return Math.max(now, Math.min(WIDEST, now + left));
}

/**
 * The least of the column that takes the rest. Chosen columns scroll before it gets too narrow to read; on the standard it gives way first,
 * so that beside an open sheet nothing has to scroll.
 */
export function fillerWidth(
	filler: Column,
	room: number,
	shown: readonly Column[],
	chosen: boolean,
	longest: Longest = {},
	widths: Widths = {}
): number {
	const least = leastWidth(filler, longest);
	return chosen || !filler.cut || room >= sum(shown, longest, { ...widths, [filler.key]: 0 })
		? least
		: 0;
}
