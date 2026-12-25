import { isImperial } from './fields.ts';
import { separatorOf, numberText, type Separator } from './numbers.ts';
import { dateParts } from './dates.ts';
import { isOwnHeader } from './own.ts';
import type { Cell, Table } from './table.ts';

export interface Column {
	/** From 0, as in the rows. */
	index: number;
	header: string;
	/** The first values below the header, as they are in the file. */
	samples: Cell[];
}

/** A table with its header found: what matching and reading work on. */
export interface Sheet {
	name: string;
	/** Dashes are empty here, and a guarding `'` is gone. `rows[0]` is row 1. */
	rows: Cell[][];
	/** From 0; null: there is none. */
	headerRow: number | null;
	/** Only those that hold something. */
	columns: Column[];
	/** What the texts of the whole sheet use for decimals; a column of its own says it better. */
	separator: Separator;
	/** An export of Gefuel. */
	own: boolean;
	/** Miles or gallons: not imported. */
	imperial: boolean;
}

/** So far down a header is looked for. */
const SEARCH = 60;
const SAMPLES = 3;

/** What people write into a cell that has no value. */
const DASH = /^['’]?\s*(?:[-–—−]+|n\/a)\s*$/i;

function cleanCell(cell: Cell): Cell {
	if (cell?.kind !== 'text') return cell;
	const text = cell.text.trim().replace(/^'/, '').trim();
	return text === '' || DASH.test(cell.text.trim()) ? null : { kind: 'text', text };
}

/** Numbers, days and texts that are one of them. */
export function isValue(cell: Cell): boolean {
	if (cell === null) return false;
	if (cell.kind !== 'text') return true;
	return numberText(cell.text, null, false) !== null || dateParts(cell.text) !== null;
}

/** The row of names above the first row of values: the nearest one that is mostly words. */
function findHeader(rows: Cell[][]): number | null {
	const values = (row: Cell[]) => row.filter(isValue).length;
	const first = rows.slice(0, SEARCH).findIndex((row) => {
		const count = values(row);
		return count >= 2 && count >= row.filter((cell) => cell?.kind === 'text').length / 2;
	});
	for (let at = first - 1; at >= 0; at -= 1) {
		const words = rows[at].filter((cell) => cell?.kind === 'text').length - values(rows[at]);
		if (words >= 2 && words > values(rows[at])) return at;
	}
	return null;
}

/** `headerRow`: chosen by the person; left out it is looked for. */
export function openSheet(table: Table, headerRow?: number | null): Sheet {
	const own = isOwnHeader(table.rows[0]);
	const rows = own ? table.rows : table.rows.map((row) => row.map(cleanCell));
	const header = own ? 0 : headerRow === undefined ? findHeader(rows) : headerRow;
	const names = header === null ? [] : rows[header];
	const below = rows.slice(header === null ? 0 : header + 1);
	const columns: Column[] = [];
	const texts: string[] = [];
	const samples = new Map<number, Cell[]>();
	for (const row of below) {
		row.forEach((cell, index) => {
			if (cell === null) return;
			const known = samples.get(index) ?? [];
			if (known.length < SAMPLES) samples.set(index, [...known, cell]);
			if (cell.kind === 'text') texts.push(cell.text);
		});
	}
	const width = Math.max(names.length, ...[...samples.keys()].map((index) => index + 1));
	for (let index = 0; index < width; index += 1) {
		const cell = names[index] ?? null;
		const title = cell?.kind === 'text' ? cell.text : cell?.kind === 'number' ? cell.value : '';
		const found = samples.get(index) ?? [];
		if (title !== '' || found.length > 0) columns.push({ index, header: title, samples: found });
	}
	const separator = separatorOf(texts.filter((text) => dateParts(text) === null));
	return {
		name: table.name,
		rows,
		headerRow: header,
		columns,
		separator: separator === 'mixed' ? null : separator,
		own,
		imperial: columns.some((column) => isImperial(column.header))
	};
}

/** The rows below the header with their place in the sheet, from 0. */
export const rowsBelow = (sheet: Sheet): { row: number; cells: Cell[] }[] =>
	sheet.rows
		.map((cells, row) => ({ row, cells }))
		.slice(sheet.headerRow === null ? 0 : sheet.headerRow + 1);

/** Sheets with the same headers in the same places take one mapping. */
export const sameColumns = (a: Sheet, b: Sheet): boolean => {
	const names = ({ columns }: Sheet) =>
		JSON.stringify(
			columns.filter(({ header }) => header).map(({ index, header }) => [index, header])
		);
	return a.headerRow !== null && b.headerRow !== null && names(a) === names(b);
};

/** The name for a new vehicle; empty when the sheet has only the one its program gave it. */
export const vehicleName = (sheet: Pick<Sheet, 'name'>): string =>
	/^(?:sheet|tabelle|table|blatt|feuil|feuille|foglio|hoja)[\s_-]*\d*$/i.test(sheet.name.trim())
		? ''
		: sheet.name.trim().slice(0, 100);
