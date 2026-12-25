import {
	Budget,
	limits,
	plainNumber,
	ReadError,
	TableBuilder,
	textCell,
	type Cell,
	type Table
} from './table.ts';
import { scanXml } from './xml.ts';
import type { Unpacked } from './zip.ts';

const CONTENT = 'content.xml';
const MANIFEST = 'META-INF/manifest.xml';

export const wantedOfOds = (name: string): boolean => name === CONTENT || name === MANIFEST;

/** A repeat count: never trusted further than one step beyond the limit. */
const repeated = (text: string | null, limit: number): number =>
	text === null ? 1 : Math.min(Math.max(Number.parseInt(text, 10) || 1, 1), limit + 1);

function timeCell(value: string): Cell {
	const [, hours, minutes, seconds] = /^PT(\d+)H(\d+)M(\d+)/.exec(value) ?? [];
	if (hours === undefined || Number(hours) > 23) return null;
	const time = [hours, minutes, seconds].map((part) => part.padStart(2, '0')).join(':');
	return { kind: 'date', date: null, time };
}

/** The value a cell states; its text counts only for texts, never for a number or a day. */
function cellOf(attribute: (name: string) => string | null, text: string): Cell {
	switch (attribute('office:value-type')) {
		case 'float':
		case 'currency':
		case 'percentage': {
			const number = plainNumber(attribute('office:value') ?? '');
			return number === null ? textCell(text) : { kind: 'number', value: number };
		}
		case 'date': {
			const [, date, time] =
				/^(\d{4}-\d{2}-\d{2})(?:T(\d{2}:\d{2}:\d{2}))?/.exec(
					attribute('office:date-value') ?? ''
				) ?? [];
			if (!date) return textCell(text);
			return { kind: 'date', date, time: !time || time === '00:00:00' ? null : time };
		}
		case 'time':
			return timeCell(attribute('office:time-value') ?? '') ?? textCell(text);
		case 'boolean':
			return textCell(attribute('office:boolean-value') ?? text);
		case 'string':
			return textCell(attribute('office:string-value') ?? text);
	}
	if (text !== '') return textCell(text);
	return attribute('table:formula') === null ? null : { kind: 'no_result' };
}

export function readOds({ parts, names, cut }: Unpacked, progress: () => void): Table[] {
	const manifest = parts.get(MANIFEST);
	if (
		names.has('encrypted-package') ||
		(manifest && new TextDecoder().decode(manifest).includes('encryption-data'))
	) {
		throw new ReadError('protected');
	}
	const content = parts.get(CONTENT);
	if (!content) throw new ReadError(cut ? 'too_many_entries' : 'damaged');

	const tables: Table[] = [];
	const budget = new Budget();
	let builder: TableBuilder | null = null;
	let name = '';
	/** Tables inside a cell or a drawing do not count, nor do comments. */
	let nested = 0;
	let skipped = 0;
	let row = 0;
	let rowRepeat = 1;
	let column = 0;
	let cells: { column: number; cell: Cell }[] = [];
	let current: { attribute: (name: string) => string | null; covered: boolean } | null = null;
	let text = '';
	let paragraphs = 0;
	let inParagraph = false;

	/** More than a cell keeps is not even collected. */
	const append = (part: string) => {
		if (text.length <= limits.cellCharacters) text += part.slice(0, limits.cellCharacters + 1);
	};

	const endCell = () => {
		if (!current) return;
		const repeat = repeated(current.attribute('table:number-columns-repeated'), limits.columns);
		const cell = current.covered ? null : cellOf(current.attribute, text);
		// One beyond the limit is enough to refuse the sheet.
		const end = Math.min(column + repeat, limits.columns + 1);
		for (let at = column; cell && at < end; at += 1) cells.push({ column: at, cell });
		column += repeat;
		current = null;
	};
	const endRow = () => {
		for (let i = 0; cells.length > 0 && i < rowRepeat; i += 1) {
			for (const { column, cell } of cells) builder?.put(row + i, column, cell);
		}
		row += rowRepeat;
	};

	scanXml(content, {
		open(element, attribute) {
			if (element === 'office:annotation') skipped += 1;
			if (element === 'table:table') {
				if (builder) nested += 1;
				else {
					if (tables.length === limits.sheets) throw new ReadError('too_many_sheets');
					progress();
					builder = new TableBuilder(budget);
					name = attribute('table:name') ?? '';
					row = 0;
				}
			}
			if (!builder || nested > 0 || skipped > 0) return;
			switch (element) {
				case 'table:table-row':
					rowRepeat = repeated(attribute('table:number-rows-repeated'), limits.rows);
					column = 0;
					cells = [];
					break;
				case 'table:table-cell':
				case 'table:covered-table-cell':
					current = { attribute, covered: element !== 'table:table-cell' };
					text = '';
					paragraphs = 0;
					break;
				case 'text:p':
					if (paragraphs > 0) append('\n');
					paragraphs += 1;
					inParagraph = true;
					break;
				case 'text:s':
					append(' '.repeat(repeated(attribute('text:c'), limits.cellCharacters)));
					break;
				case 'text:tab':
					append('\t');
					break;
				case 'text:line-break':
					append('\n');
			}
		},
		close(element) {
			if (element === 'office:annotation') skipped -= 1;
			if (element === 'table:table') {
				if (nested > 0) nested -= 1;
				else if (builder) {
					tables.push(builder.build(name));
					builder = null;
				}
			}
			if (!builder || nested > 0 || skipped > 0) return;
			if (element === 'table:table-cell' || element === 'table:covered-table-cell') endCell();
			else if (element === 'table:table-row') endRow();
			else if (element === 'text:p') inParagraph = false;
		},
		text(part) {
			// Between the paragraphs there are only line breaks of the file itself.
			if (current && inParagraph && nested === 0 && skipped === 0) append(part);
		}
	});
	return tables;
}
