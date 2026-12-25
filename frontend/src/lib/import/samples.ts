import { strToU8, zipSync } from 'fflate';
import type { Cell, Table } from './table.ts';

// Only for the unit tests of this folder. All stations, days and numbers are made up.

export const zip = (files: Record<string, string | Uint8Array>): Uint8Array =>
	zipSync(
		Object.fromEntries(
			Object.entries(files).map(([name, content]) => [
				name,
				typeof content === 'string' ? strToU8(content) : content
			])
		)
	);

const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';

interface Book {
	/** The XML inside `<sheetData>` by sheet name. */
	sheets: Record<string, string>;
	/** The XML of the `<si>` elements. */
	strings?: string;
	/** Number formats of the cell styles: style 1 is the first. A number is a built-in format. */
	formats?: (string | number)[];
	date1904?: boolean;
	more?: Record<string, string | Uint8Array>;
}

/** A small XLSX file as spreadsheet programs write it. */
export function xlsx({
	sheets,
	strings = '',
	formats = [],
	date1904,
	more = {}
}: Book): Uint8Array {
	const names = Object.keys(sheets);
	const relation = (id: string, kind: string, target: string) =>
		`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/${kind}" Target="${target}"/>`;
	const custom = formats.flatMap((code, i) =>
		typeof code === 'string'
			? [`<numFmt numFmtId="${200 + i}" formatCode="${code.replaceAll('"', '&quot;')}"/>`]
			: []
	);
	const styles = formats.map(
		(code, i) => `<xf numFmtId="${typeof code === 'number' ? code : 200 + i}"/>`
	);
	return zip({
		'xl/workbook.xml': `${HEAD}<workbook xmlns:r="r"><workbookPr${date1904 ? ' date1904="1"' : ''}/><sheets>${names
			.map((name, i) => `<sheet name="${name}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`)
			.join('')}</sheets></workbook>`,
		'xl/_rels/workbook.xml.rels': `${HEAD}<Relationships>${names
			.map((_, i) => relation(`rId${i + 1}`, 'worksheet', `worksheets/sheet${i + 1}.xml`))
			.join('')}${relation('rId99', 'styles', 'styles.xml')}</Relationships>`,
		'xl/styles.xml': `${HEAD}<styleSheet><numFmts>${custom.join('')}</numFmts><cellStyleXfs><xf numFmtId="14"/></cellStyleXfs><cellXfs><xf numFmtId="0"/>${styles.join('')}</cellXfs></styleSheet>`,
		'xl/sharedStrings.xml': `${HEAD}<sst>${strings}</sst>`,
		...Object.fromEntries(
			names.map((name, i) => [
				`xl/worksheets/sheet${i + 1}.xml`,
				`${HEAD}<worksheet><sheetData>${sheets[name]}</sheetData></worksheet>`
			])
		),
		...more
	});
}

/** An ODS file with this XML inside its `<office:spreadsheet>`. */
export const ods = (inside: string, more: Record<string, string> = {}): Uint8Array =>
	zip({
		mimetype: 'application/vnd.oasis.opendocument.spreadsheet',
		'content.xml': `${HEAD}<office:document-content><office:body><office:spreadsheet>${inside}</office:spreadsheet></office:body></office:document-content>`,
		...more
	});

/** Numbers become number cells, "2026-03-01" a day, other texts stay texts, `undefined` a formula without a result. */
export const cell = (value: string | number | null | undefined): Cell => {
	if (value === undefined) return { kind: 'no_result' };
	if (value === null || value === '') return null;
	if (typeof value === 'number') return { kind: 'number', value: String(value) };
	return /^\d{4}-\d{2}-\d{2}$/.test(value)
		? { kind: 'date', date: value, time: null }
		: { kind: 'text', text: value };
};

export type Value = string | number | null | undefined;

export const table = (rows: Value[][], name = 'Roller'): Table => ({
	name,
	hidden: false,
	refused: null,
	rows: rows.map((row) => row.map(cell))
});
