import type { HistoryKind } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';

/**
 * The columns of the history as a table, in their order. Everything about a column is data here, so that people can
 * choose columns and widths later without another component.
 */
export type ColumnKey =
	'day' | 'station' | 'litres' | 'price' | 'odometer' | 'consumption' | 'paid';

export interface Column {
	key: ColumnKey;
	title: () => string;
	/** The least it takes, in px at normal text size, with its padding. */
	width: number;
	/** What one character of its longest text takes; 0: a longer text takes its room from the station, which is cut. */
	perCharacter: number;
	/** Numbers stand at the end, in digits of equal width. */
	end: boolean;
	/** When there is no room: 1 leaves first. Without it the column always stays. */
	leaves?: number;
}

export const columns: readonly Column[] = [
	{ key: 'day', title: m.column_day, width: 104, perCharacter: 7, end: false },
	{ key: 'station', title: m.stop_station, width: 112, perCharacter: 0, end: false },
	{ key: 'litres', title: m.stop_litres, width: 66, perCharacter: 8.6, end: true },
	{
		key: 'price',
		title: m.detail_price_per_l,
		width: 84,
		perCharacter: 8.6,
		end: true,
		leaves: 2
	},
	{
		key: 'odometer',
		title: m.column_odometer,
		width: 86,
		perCharacter: 8.6,
		end: true,
		leaves: 1
	},
	{ key: 'consumption', title: m.detail_consumption, width: 118, perCharacter: 0, end: true },
	{ key: 'paid', title: m.stop_paid, width: 106, perCharacter: 9.6, end: true }
];

/**
 * The columns of what is shown. With costs in the list the station's column says what an entry was, and the one of the consumption the
 * kind of a cost; for costs alone nothing stands in litres and price per litre.
 */
export function columnsFor(kind: HistoryKind, hasCosts: boolean): readonly Column[] {
	if (!hasCosts || kind === 'fuel') return columns;
	const titles: Partial<Record<ColumnKey, () => string>> = {
		station: m.column_what,
		consumption: kind === 'costs' ? m.column_kind : m.column_consumption_or_kind
	};
	return columns
		.filter(({ key }) => kind !== 'costs' || (key !== 'litres' && key !== 'price'))
		.map((column) => ({
			...column,
			title: titles[column.key] ?? column.title,
			// What an entry was says more than its litres: with an icon before it, it needs the room.
			...(column.key === 'station' ? { width: 150 } : {}),
			...(column.key === 'litres' ? { leaves: 3 } : {})
		}));
}

const PADDING = 20;

/**
 * The columns that fit into `room` (px at normal text size). `longest`: the number of characters of the longest text per
 * column, so that large numbers are never cut: they push a column out earlier.
 */
export function visibleColumns(
	room: number,
	longest: Partial<Record<ColumnKey, number>> = {},
	all: readonly Column[] = columns
): Column[] {
	const width = (column: Column) =>
		Math.max(column.width, (longest[column.key] ?? 0) * column.perCharacter + PADDING);
	const leaving = all
		.filter(({ leaves }) => leaves !== undefined)
		.sort((a, b) => (a.leaves ?? 0) - (b.leaves ?? 0));
	let shown = [...all];
	for (const next of leaving) {
		if (shown.reduce((sum, column) => sum + width(column), 0) <= room) break;
		shown = shown.filter((column) => column !== next);
	}
	return shown;
}
