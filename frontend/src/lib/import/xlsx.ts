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
import { scanXml, type XmlHandler } from './xml.ts';
import type { Unpacked } from './zip.ts';

const WORKBOOK = 'xl/workbook.xml';
const RELATIONS = 'xl/_rels/workbook.xml.rels';
const STRINGS = 'xl/sharedStrings.xml';
const STYLES = 'xl/styles.xml';

/** All that is opened of an XLSX file; macros, links, pictures and the document's properties are not. */
export const wantedOfXlsx = (name: string): boolean =>
	[WORKBOOK, RELATIONS, STRINGS, STYLES].includes(name) ||
	/^xl\/worksheets\/[^/]+\.xml$/.test(name);

const local = (name: string): string => name.slice(name.indexOf(':') + 1);

type Attribute = (name: string) => string | null;

/** Element names without their prefix: some programs write `x:row`. */
function scan(part: Uint8Array, handler: Partial<XmlHandler>): void {
	scanXml(part, {
		open: (name, attribute) => handler.open?.(local(name), attribute),
		close: (name) => handler.close?.(local(name)),
		text: (text) => handler.text?.(text)
	});
}

/** `_x000D_` stands for a control character; a line break of two characters becomes one. */
const unescape = (text: string): string =>
	text
		.replace(/_x([0-9A-Fa-f]{4})_/g, (_, hex: string) => String.fromCharCode(parseInt(hex, 16)))
		.replaceAll('\r\n', '\n');

/** The built-in number formats for days and times. */
const isDateId = (id: number): boolean =>
	(id >= 14 && id <= 22) ||
	(id >= 27 && id <= 36) ||
	(id >= 45 && id <= 47) ||
	(id >= 50 && id <= 58);

/** Whether a number with this format is a day or a time. A duration (`[h]:mm`) is none. */
export function isDateFormat(code: string): boolean {
	if (/\[(?:h+|m+|s+)\]/i.test(code)) return false;
	const signs = code
		.replace(/"[^"]*"|\[[^\]]*\]|[\\_*]./g, '')
		.replace(/s+[.,]0+/gi, 's')
		.split(';')[0];
	// "CHF 0.00" holds an H, but also a place for digits.
	return /[ymdhs]/i.test(signs) && !/[0#?]/.test(signs);
}

function readStyles(part: Uint8Array): boolean[] {
	const custom = new Map<number, string>();
	const dates: boolean[] = [];
	let inside = false;
	scan(part, {
		open(name, attribute) {
			if (name === 'numFmt') {
				custom.set(Number(attribute('numFmtId')), attribute('formatCode') ?? '');
			} else if (name === 'cellXfs') inside = true;
			else if (name === 'xf' && inside) {
				const id = Number(attribute('numFmtId') ?? 0);
				const code = custom.get(id);
				dates.push(code === undefined ? isDateId(id) : isDateFormat(code));
			}
		},
		close(name) {
			if (name === 'cellXfs') inside = false;
		}
	});
	return dates;
}

/** Collects the text of `<t>` elements, without the reading aids of East Asian texts. */
class Texts {
	text = '';
	#inside = false;
	#aid = false;
	open(name: string): void {
		if (name === 't') this.#inside = !this.#aid;
		else if (name === 'rPh') this.#aid = true;
	}
	close(name: string): void {
		if (name === 't') this.#inside = false;
		else if (name === 'rPh') this.#aid = false;
	}
	add(text: string): void {
		if (this.#inside) this.text += text;
	}
	take(): string {
		const text = unescape(this.text);
		this.text = '';
		return text;
	}
}

function readStrings(part: Uint8Array): Cell[] {
	const strings: Cell[] = [];
	const texts = new Texts();
	scan(part, {
		open: (name) => texts.open(name),
		close(name) {
			texts.close(name);
			if (name === 'si') strings.push(textCell(texts.take()));
		},
		text: (text) => texts.add(text)
	});
	return strings;
}

const DAY_S = 86_400;
const LAST_SERIAL = 2_958_466;

/**
 * A day serial as day and time. The older system counts from 1900 and knows a 29 February 1900 that never was; the
 * one of old Mac files counts from 1904. Below one day it is a time.
 */
export function serialDate(serial: number, from1904: boolean): Cell {
	const seconds = Math.round(serial * DAY_S);
	const day = Math.floor(seconds / DAY_S);
	if (!(seconds >= 0) || day >= LAST_SERIAL) return null;
	const rest = seconds - day * DAY_S;
	const time = new Date(rest * 1000).toISOString().slice(11, 19);
	if (serial < 1 && !(from1904 && serial === 0)) return { kind: 'date', date: null, time };
	if (!from1904 && day === 60) return null;
	const start = from1904 ? Date.UTC(1904, 0, 1) : Date.UTC(1899, 11, day < 60 ? 31 : 30);
	const date = new Date(start + day * DAY_S * 1000).toISOString().slice(0, 10);
	return { kind: 'date', date, time: rest === 0 ? null : time };
}

const REFERENCE = /^([A-Z]{1,3})(\d{1,7})$/;

/** "B5" as row 4 and column 1. */
function placeOf(reference: string): { row: number; column: number } {
	const match = REFERENCE.exec(reference);
	if (!match) throw new ReadError('damaged');
	const column = [...match[1]].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0);
	return { row: Number(match[2]) - 1, column: column - 1 };
}

interface Book {
	strings: Cell[];
	dates: boolean[];
	from1904: boolean;
	budget: Budget;
}

function readSheet(part: Uint8Array, name: string, hidden: boolean, book: Book): Table {
	const builder = new TableBuilder(book.budget);
	const texts = new Texts();
	let row = -1;
	let column = -1;
	let type = 'n';
	let isDate = false;
	let formula = false;
	/** The text of `<v>`; null without one. */
	let value: string | null = null;
	let inValue = false;

	const cell = (): Cell => {
		if (type === 'inlineStr') return textCell(texts.take());
		if (value === null) return formula ? { kind: 'no_result' } : null;
		switch (type) {
			case 's':
				return book.strings[Number(value)] ?? null;
			case 'b':
				return textCell(value.trim() === '1' ? 'true' : 'false');
			case 'd': {
				const [, date, time] = /^(\d{4}-\d{2}-\d{2})(?:T(\d{2}:\d{2}:\d{2}))?/.exec(value) ?? [];
				if (!date) return textCell(value);
				return { kind: 'date', date, time: !time || time === '00:00:00' ? null : time };
			}
			case 'str':
			case 'e':
				return textCell(unescape(value));
		}
		const number = plainNumber(value);
		if (number === null) return textCell(value);
		return (
			(isDate && serialDate(Number(number), book.from1904)) || { kind: 'number', value: number }
		);
	};

	const start = (element: string, attribute: Attribute) => {
		if (element === 'row') {
			const told = attribute('r');
			if (told !== null && !/^\d{1,7}$/.test(told)) throw new ReadError('damaged');
			row = told === null ? row + 1 : Number(told) - 1;
			column = -1;
		} else if (element === 'c') {
			const reference = attribute('r');
			if (reference === null) column += 1;
			else ({ row, column } = placeOf(reference));
			type = attribute('t') ?? 'n';
			isDate = book.dates[Number(attribute('s') ?? 0)] ?? false;
			formula = false;
			value = null;
			texts.text = '';
		} else if (element === 'f') formula = true;
		else if (element === 'v') {
			value = '';
			inValue = true;
		} else texts.open(element);
	};
	scan(part, {
		open: start,
		close(element) {
			if (element === 'v') inValue = false;
			else if (element === 'c') builder.put(row, column, cell());
			else texts.close(element);
		},
		text(text) {
			if (inValue) value += text;
			else texts.add(text);
		}
	});
	return builder.build(name, hidden);
}

/** Only the results stored in the file count: formulas are never calculated. */
export function readXlsx({ parts, cut }: Unpacked, progress: () => void): Table[] {
	const part = (name: string): Uint8Array => {
		const found = parts.get(name);
		if (!found) throw new ReadError(cut ? 'too_many_entries' : 'damaged');
		return found;
	};
	const targets = new Map<string, string>();
	scan(part(RELATIONS), {
		open(name, attribute) {
			const [id, target] = [attribute('Id'), attribute('Target')];
			// Diagrams on a page of their own are sheets, too, but hold no cells.
			if (name !== 'Relationship' || !id || !target) return;
			if (!attribute('Type')?.endsWith('/worksheet')) return;
			targets.set(id, target.startsWith('/') ? target.slice(1) : `xl/${target}`);
		}
	});
	const sheets: { name: string; hidden: boolean; path: string }[] = [];
	let from1904 = false;
	scan(part(WORKBOOK), {
		open(name, attribute) {
			if (name === 'workbookPr') {
				from1904 = ['1', 'true'].includes(attribute('date1904') ?? '');
			} else if (name === 'sheet') {
				const path = targets.get(attribute('r:id') ?? '');
				if (!path) return;
				const hidden = (attribute('state') ?? 'visible') !== 'visible';
				sheets.push({ name: attribute('name') ?? '', hidden, path });
			}
		}
	});
	if (sheets.length > limits.sheets) throw new ReadError('too_many_sheets');
	const [strings, styles] = [parts.get(STRINGS), parts.get(STYLES)];
	if (cut && !(strings && styles)) throw new ReadError('too_many_entries');
	const book: Book = {
		strings: strings ? readStrings(strings) : [],
		dates: styles ? readStyles(styles) : [],
		from1904,
		budget: new Budget()
	};
	return sheets.map(({ name, hidden, path }) => {
		progress();
		return readSheet(part(path), name, hidden, book);
	});
}
