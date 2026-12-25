import { strToU8 } from 'fflate';
import { describe, expect, it, vi } from 'vitest';
import { readTables } from './read.ts';
import { ods, xlsx, zip } from './samples.ts';
import { limits, plainNumber, ReadError, type Cell, type ReadErrorCode } from './table.ts';
import { isDateFormat, serialDate } from './xlsx.ts';

const text = (value: string): Cell => ({ kind: 'text', text: value });
const number = (value: string): Cell => ({ kind: 'number', value });
const day = (date: string | null, time: string | null = null): Cell => ({
	kind: 'date',
	date,
	time
});

const rowsOf = (bytes: Uint8Array) => readTables(bytes)[0].rows;
const texts = (bytes: Uint8Array) =>
	rowsOf(bytes).map((row) => row.map((cell) => (cell?.kind === 'text' ? cell.text : null)));

const refusal = (bytes: Uint8Array): ReadErrorCode | null => {
	try {
		readTables(bytes);
		return null;
	} catch (error) {
		if (error instanceof ReadError) return error.code;
		throw error;
	}
};

describe('CSV', () => {
	it.each([
		[
			'semicolons and decimal commas',
			'a;b\r\n1,5;2,5\r\n',
			[
				['a', 'b'],
				['1,5', '2,5']
			]
		],
		[
			'commas',
			'a,b\n1.5,2\n',
			[
				['a', 'b'],
				['1.5', '2']
			]
		],
		[
			'tabs',
			'a\tb\n1,5\t2',
			[
				['a', 'b'],
				['1,5', '2']
			]
		],
		['the hint for Excel', 'sep=;\na;b,c,d\n', [['a', 'b,c,d']]],
		['quotes', '"a;1";"say ""hi""\nthere"\n', [['a;1', 'say "hi"\nthere']]],
		['an empty line and an empty end', 'a;b\n\n;c;\n', [['a', 'b'], [], [null, 'c']]]
	])('%s', (_, csv, expected) => {
		expect(texts(strToU8(csv))).toEqual(expected);
	});

	it('knows the character set', () => {
		expect(texts(new Uint8Array([0xef, 0xbb, 0xbf, ...strToU8('Zähler;b')]))).toEqual([
			['Zähler', 'b']
		]);
		// "Zähler" as Windows-1252, which is no UTF-8.
		const windows = new Uint8Array([0x5a, 0xe4, ...strToU8('hler;b')]);
		expect(texts(windows)[0][0]).toBe('Zähler');
	});

	it.each<[string, string | Uint8Array, ReadErrorCode]>([
		['a quote without an end', 'a;"b\nc;d', 'csv_quotes'],
		['text behind a quote', '"a"b;c', 'csv_quotes'],
		['zeros', 'a;b\0', 'unsupported'],
		['a web page', '<html><table>', 'unsupported'],
		['nothing', '', 'empty'],
		['only blanks', ' ;\n;', 'empty'],
		['too many rows', 'a;b\n'.repeat(limits.rows + 1), 'too_many_rows'],
		['too many columns', 'a;'.repeat(limits.columns) + 'a', 'too_many_columns'],
		['too large', new Uint8Array(limits.fileBytes + 1).fill(65), 'too_big']
	])('refuses %s', (_, content, code) => {
		expect(refusal(typeof content === 'string' ? strToU8(content) : content)).toBe(code);
	});

	it('takes exactly the largest table', () => {
		expect(rowsOf(strToU8('a;b\n'.repeat(limits.rows)))).toHaveLength(limits.rows);
		expect(rowsOf(strToU8('a;'.repeat(limits.columns - 1) + 'a'))[0]).toHaveLength(limits.columns);
	});

	it('cuts a cell that no field could hold', () => {
		const [[cell]] = texts(strToU8(`${'x'.repeat(5000)};b`));
		expect(cell).toHaveLength(limits.cellCharacters);
	});
});

it('counts the cells of a CSV file', () => {
	const lines = (count: number) =>
		new TextEncoder().encode(`${Array(limits.columns).fill('1').join(';')}\n`.repeat(count));
	expect(readTables(lines(5000))[0].rows).toHaveLength(5000);
	expect(refusal(lines(9000))).toBe('too_much_content');
});

describe('XLSX', () => {
	it('reads every kind of cell, by its place', () => {
		const file = xlsx({
			strings:
				'<si><t>Datum</t></si><si><r><t>Tank</t></r><r><t xml:space="preserve">stelle &amp; Ort</t></r><rPh><t>no</t></rPh></si>',
			formats: ['[$-807]dddd, d. mmmm yyyy', '0.00" CHF"'],
			sheets: {
				'Roller &amp; Co': `
					<row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row>
					<row r="3"><c r="A3" s="1"><v>46082</v></c><c r="B3" s="2"><v>1.8590000000000002E1</v></c>
						<c r="C3" t="inlineStr"><is><t>Dorf</t></is></c><c r="D3" t="b"><v>1</v></c>
						<c r="E3" t="str"><f>A1</f><v>x</v></c><c r="F3" t="e"><v>#DIV/0!</v></c>
						<c r="G3"><f>B3*2</f></c><c r="H3" s="1"/></row>`
			}
		});
		const [sheet] = readTables(file);
		expect(sheet.name).toBe('Roller & Co');
		expect(sheet.rows).toEqual([
			[text('Datum'), null, text('Tankstelle & Ort')],
			[],
			[
				day('2026-03-01'),
				number('18.590000000000002'),
				text('Dorf'),
				text('true'),
				text('x'),
				text('#DIV/0!'),
				{ kind: 'no_result' }
			]
		]);
	});

	it('reads both date systems', () => {
		const sheets = { A: '<row><c s="1"><v>44620.5</v></c></row>' };
		expect(rowsOf(xlsx({ sheets, formats: [22] }))).toEqual([[day('2022-02-28', '12:00:00')]]);
		expect(rowsOf(xlsx({ sheets, formats: [22], date1904: true }))).toEqual([
			[day('2026-03-01', '12:00:00')]
		]);
	});

	it.each<[number, boolean, Cell]>([
		[1, false, day('1900-01-01')],
		[59, false, day('1900-02-28')],
		// 29 February 1900 is a mistake of the format, not a day.
		[60, false, null],
		[61, false, day('1900-03-01')],
		[0, true, day('1904-01-01')],
		[0.75, false, day(null, '18:00:00')],
		// One tenth of a second below midnight is midnight.
		[46081.999999, false, day('2026-03-01')],
		[-1, false, null]
	])('serial %d (from 1904: %s)', (serial, from1904, expected) => {
		expect(serialDate(serial, from1904)).toEqual(expected);
	});

	it.each([
		['dd.mm.yyyy', true],
		['h:mm:ss.000', true],
		['[$-409]d-mmm-yy;@', true],
		['[h]:mm', false],
		['0.00" days"', false],
		['CHF 0.00', false],
		['0.00\\ "h"', false],
		['General', false]
	])('the format %s is a date: %s', (code, expected) => {
		expect(isDateFormat(code)).toBe(expected);
	});

	it('counts the cells of all sheets together, and takes 5000 stops in 60 columns', () => {
		const line = `<row>${'<c><v>1</v></c>'.repeat(limits.columns)}</row>`;
		const stops = line.repeat(5000);
		expect(readTables(xlsx({ sheets: { a: stops } }))[0].rows).toHaveLength(5000);
		expect(refusal(xlsx({ sheets: { a: stops, b: stops } }))).toBe('too_much_content');
	});

	it('cuts the names of sheets', () => {
		const long = 'n'.repeat(5000);
		const [sheet] = readTables(xlsx({ sheets: { [long]: '<row><c><v>1</v></c></row>' } }));
		expect(sheet.name).toHaveLength(200);
		const [table] = readTables(
			ods(
				`<table:table table:name="${long}"><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell></table:table-row></table:table>`
			)
		);
		expect(table.name).toHaveLength(200);
	});

	it('leaves a sheet with too many rows out and keeps the others', () => {
		const far = (row: number) => `<row r="${row}"><c r="A${row}"><v>1</v></c></row>`;
		const tables = readTables(
			xlsx({ sheets: { big: far(limits.rows + 1), good: far(limits.rows) } })
		);
		expect(tables.map(({ refused }) => refused)).toEqual(['too_many_rows', null]);
		expect(tables[1].rows).toHaveLength(limits.rows);
		// Formats alone do not make a sheet large.
		expect(
			refusal(xlsx({ sheets: { a: `${far(1)}<row r="1048576"><c r="XFD9" s="0"/></row>` } }))
		).toBeNull();
	});
});

describe('archives', () => {
	const good = { a: '<row><c><v>1</v></c></row>' };
	const many = (count: number) =>
		Object.fromEntries(Array.from({ length: count }, (_, i) => [`s${i}`, good.a]));
	const spaces = (bytes: number) => new Uint8Array(bytes).fill(32);
	const MB = 1024 * 1024;

	it.each<[string, () => Uint8Array, ReadErrorCode]>([
		[
			'an entry that unpacks to more than 30 MB',
			() => xlsx({ sheets: good, more: { 'xl/sharedStrings.xml': spaces(31 * MB) } }),
			'too_much_content'
		],
		[
			'entries that unpack to more than 50 MB together',
			() =>
				xlsx({
					sheets: good,
					more: { 'xl/sharedStrings.xml': spaces(26 * MB), 'xl/styles.xml': spaces(26 * MB) }
				}),
			'too_much_content'
		],
		['too many sheets', () => xlsx({ sheets: many(limits.sheets + 1) }), 'too_many_sheets'],
		[
			'a document type',
			() => xlsx({ sheets: good, more: { 'xl/styles.xml': '<!DOCTYPE a><styleSheet/>' } }),
			'forbidden_xml'
		],
		[
			'an entity',
			() =>
				xlsx({
					sheets: good,
					more: { 'xl/styles.xml': '<styleSheet><!ENTITY a "b"></styleSheet>' }
				}),
			'forbidden_xml'
		],
		[
			'an entity nobody declared',
			() => xlsx({ sheets: { a: '<row><c t="str"><v>&a;</v></c></row>' } }),
			'damaged'
		],
		['tags that do not match', () => xlsx({ sheets: { a: '<row></c>' } }), 'damaged'],
		['a cut file', () => xlsx({ sheets: good }).slice(0, 400), 'damaged'],
		['another archive', () => zip({ 'readme.txt': 'a' }), 'unsupported'],
		['Numbers', () => zip({ 'Index/Document.iwa': 'a' }), 'numbers'],
		['an old XLS', () => new Uint8Array([0xd0, 0xcf, 0x11, 0xe0, 0, 0]), 'xls'],
		[
			'a password (Excel)',
			() =>
				new Uint8Array([
					...[0xd0, 0xcf, 0x11, 0xe0],
					...[...'EncryptedPackage'].flatMap((letter) => [letter.charCodeAt(0), 0])
				]),
			'protected'
		],
		[
			'a password (LibreOffice)',
			() => ods('', { 'META-INF/manifest.xml': '<manifest:encryption-data/>' }),
			'protected'
		]
	])('refuses %s', (_, file, code) => {
		expect(refusal(file())).toBe(code);
	});

	it('does not believe the sizes a bomb claims', () => {
		const file = xlsx({ sheets: good, more: { 'xl/sharedStrings.xml': spaces(31 * MB) } });
		const view = new DataView(file.buffer, file.byteOffset);
		for (let at = 0; at < file.length - 28; at += 1) {
			if (view.getUint32(at, true) === 0x02014b50) view.setUint32(at + 24, 10, true);
			if (view.getUint32(at, true) === 0x04034b50) view.setUint32(at + 22, 10, true);
		}
		expect(refusal(file)).toBe('too_much_content');
	});

	it('looks at 200 entries at most', () => {
		const filler = (count: number) =>
			Object.fromEntries(Array.from({ length: count }, (_, i) => [`media/${i}`, 'x']));
		// Pictures behind the sheets do not matter; sheets behind too many of them are not found.
		expect(refusal(xlsx({ sheets: good, more: filler(300) }))).toBeNull();
		const file = zip({ ...filler(300), 'xl/workbook.xml': '<workbook/>' });
		expect(refusal(file)).toBe('too_many_entries');
	});

	it('does not believe the number of entries either', () => {
		const file = xlsx({ sheets: good });
		const view = new DataView(file.buffer, file.byteOffset);
		view.setUint16(file.length - 22 + 10, 0xffff, true);
		expect(refusal(file)).toBe('damaged');
	});
});

describe('ODS', () => {
	const row = (cells: string, repeat = 1) =>
		`<table:table-row table:number-rows-repeated="${repeat}">${cells}</table:table-row>`;
	const sheet = (rows: string, name = 'A') =>
		`<table:table table:name="${name}">${rows}</table:table>`;
	const float =
		'<table:table-cell office:value-type="float" office:value="7.5"><text:p>7,50</text:p></table:table-cell>';

	it('reads every kind of cell', () => {
		const cells = `
			<table:table-cell office:value-type="string"><text:p>a<text:s text:c="2"/>b</text:p><text:p>c</text:p>
				<office:annotation><text:p>a comment</text:p></office:annotation></table:table-cell>
			${float}
			<table:table-cell table:number-columns-repeated="2"/>
			<table:table-cell office:value-type="date" office:date-value="2026-03-01"><text:p>So 1. März</text:p></table:table-cell>
			<table:table-cell office:value-type="date" office:date-value="2026-03-01T07:30:00"/>
			<table:table-cell office:value-type="time" office:time-value="PT07H30M00S"/>
			<table:covered-table-cell office:value-type="float" office:value="1"/>
			<table:table-cell table:formula="of:=1+1"/>`;
		expect(rowsOf(ods(sheet(row(cells))))).toEqual([
			[
				text('a  b\nc'),
				number('7.5'),
				null,
				null,
				day('2026-03-01'),
				day('2026-03-01', '07:30:00'),
				day(null, '07:30:00'),
				null,
				{ kind: 'no_result' }
			]
		]);
	});

	it('never expands repeated cells beyond the limits', () => {
		const empty = row('<table:table-cell table:number-columns-repeated="16384"/>', 1_048_000);
		expect(rowsOf(ods(sheet(row(float, 3) + empty)))).toHaveLength(3);
		const wide = float.replace('>', ' table:number-columns-repeated="99999999999">');
		expect(refusal(ods(sheet(row(wide))))).toBe('too_many_columns');
		expect(refusal(ods(sheet(row(float, 999_999_999))))).toBe('too_many_rows');
		expect(refusal(ods(sheet(row(float)).repeat(limits.sheets + 1)))).toBe('too_many_sheets');
	});

	it('counts the cells of all sheets together', () => {
		// Every sheet keeps to the limits for itself: 20 000 rows of 60 cells.
		const full = float.replace('>', ` table:number-columns-repeated="${limits.columns}">`);
		const most = sheet(row(full, limits.rows)).repeat(limits.sheets);
		expect(refusal(ods(most))).toBe('too_much_content');
		// One cell at the end of each row: few hold something, but the empty ones before it are kept.
		const far = row(`<table:table-cell table:number-columns-repeated="59"/>${float}`, limits.rows);
		expect(refusal(ods(sheet(far)))).toBeNull();
		expect(refusal(ods(sheet(far).repeat(2)))).toBe('too_much_content');
		// Empty ones behind the last cell are neither kept nor counted.
		const short = row(
			`${float}<table:table-cell table:number-columns-repeated="59"/>`,
			limits.rows
		);
		const tables = readTables(ods(sheet(short).repeat(limits.sheets)));
		expect(tables).toHaveLength(limits.sheets);
		expect(tables[0].rows[0]).toHaveLength(1);
	});

	it('collects no more cells of a row than it takes', () => {
		const wide = float.replace('>', ' table:number-columns-repeated="61">');
		const file = ods(sheet(row(wide.repeat(200))));
		const push = vi.spyOn(Array.prototype, 'push');
		const code = refusal(file);
		const pushed = push.mock.calls.length;
		push.mockRestore();
		expect(code).toBe('too_many_columns');
		expect(pushed).toBeLessThan(5000);
	});

	it('stops collecting a text once it is longer than what is kept', () => {
		// 600 million blanks: longer than a text can be.
		const blanks = '<text:s text:c="2000"/>'.repeat(300_000);
		const cell = `<table:table-cell office:value-type="string"><text:p>a${blanks}</text:p></table:table-cell>`;
		const [[read]] = rowsOf(ods(sheet(row(cell))));
		expect(read).toMatchObject({ kind: 'text' });
	});

	it('refuses a document type', () => {
		const file = zip({ 'content.xml': '<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>' });
		expect(refusal(file)).toBe('forbidden_xml');
	});
});

it.each([
	['1.859E-1', '0.1859'],
	['4.8215E4', '48215'],
	['-0.0', '0'],
	['.5', '0.5'],
	['1e999', null],
	['12a', null],
	['', null]
])('the number %s of a file is %s', (written, expected) => {
	expect(plainNumber(written)).toBe(expected);
});
