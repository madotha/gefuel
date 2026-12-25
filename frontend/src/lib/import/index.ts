/**
 * The import of fuel stops from a spreadsheet, as far as it happens in the browser. The order of the calls:
 *
 *   1. readFile(file)              the tables of the file, read in a worker; rejects with a ReadError
 *   2. openSheet(table)            the header, its columns with samples; again with another header row when chosen.
 *                                  `imperial`: refuse it. vehicleName(sheet) is the name for a new vehicle
 *   3. matchColumns(sheet)         which column is which field; setUse(match, column, use) for each correction.
 *                                  sameColumns(a, b): both sheets take the same match
 *   4. reviewColumns(sheet, match) what is still missing or has to be asked; after each correction
 *   5. checkRows(sheet, match, …)  rows as requests with their doubts, the start row and what was left out; again after
 *                                  each answer, always from the start: `changes` holds what the person said per row
 *   6. isOpen(row)                 something must be settled first
 *      stopsToImport(rows)         `{row, stop}` for the server, to check and to store
 *
 * Nothing in the file is ever corrected silently: what is not certain is a doubt with the actions the page offers. All
 * rows and columns count from 0. Another kind of entry is another catalogue (fields.ts) and its own `readRows`.
 */
import type { Match } from './match.ts';
import { findDoubts, type CheckedRows } from './doubts.ts';
import { readRows, type ImportOptions } from './rows.ts';
import type { Sheet } from './structure.ts';

export { readFile } from './client.ts';
export { limits, ReadError, type Cell, type ReadErrorCode, type Table } from './table.ts';
export { openSheet, sameColumns, vehicleName, type Column, type Sheet } from './structure.ts';
export { catalogues, fieldKeys, type EntryKind, type FieldKey, type Need } from './fields.ts';
export {
	matchColumns,
	reviewColumns,
	setUse,
	type ColumnMatch,
	type ColumnUse,
	type Match,
	type Question,
	type Review
} from './match.ts';
export type { DateOrder } from './dates.ts';
export { doubtKey, type Doubt, type DoubtAction, type DoubtCode, type Severity } from './doubt.ts';
export type { LeftReason } from './classify.ts';
export {
	rowIds,
	type Answers,
	type Changes,
	type ImportOptions,
	type ImportRow,
	type RowChange,
	type StartRow,
	type Target
} from './rows.ts';
export { isOpen, stopsToImport, type CheckedRows } from './doubts.ts';

export const checkRows = (sheet: Sheet, match: Match, options: ImportOptions): CheckedRows =>
	findDoubts(readRows(sheet, match, options), options);
