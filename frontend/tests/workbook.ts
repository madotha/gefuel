import { strToU8, zipSync } from 'fflate';

/** A number, a text, a day ("2025-03-01"), or nothing. */
export type Value = string | number | null;

const DAY = /^\d{4}-\d{2}-\d{2}$/;
/** Days since the end of 1899, as spreadsheets count them. */
const serial = (day: string): number => Date.parse(`${day}T00:00:00Z`) / 86_400_000 + 25_569;

/** A small XLSX file as a spreadsheet program writes it, with real days. All data in it is made up by the test. */
export function workbook(sheets: Record<string, Value[][]>): Buffer {
	const names = Object.keys(sheets);
	const cell = (value: Value) =>
		value === null
			? '<c/>'
			: typeof value === 'number'
				? `<c><v>${value}</v></c>`
				: DAY.test(value)
					? `<c s="1"><v>${serial(value)}</v></c>`
					: `<c t="inlineStr"><is><t>${value}</t></is></c>`;
	const relation = (id: string, kind: string, target: string) =>
		`<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/${kind}" Target="${target}"/>`;
	const files: Record<string, string> = {
		'xl/workbook.xml': `<workbook xmlns:r="r"><workbookPr/><sheets>${names
			.map((name, i) => `<sheet name="${name}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`)
			.join('')}</sheets></workbook>`,
		'xl/_rels/workbook.xml.rels': `<Relationships>${names
			.map((_, i) => relation(`rId${i + 1}`, 'worksheet', `worksheets/sheet${i + 1}.xml`))
			.join('')}${relation('rId99', 'styles', 'styles.xml')}</Relationships>`,
		'xl/styles.xml':
			'<styleSheet><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>'
	};
	names.forEach((name, i) => {
		const rows = sheets[name].map((row) => `<row>${row.map(cell).join('')}</row>`).join('');
		files[`xl/worksheets/sheet${i + 1}.xml`] =
			`<worksheet><sheetData>${rows}</sheetData></worksheet>`;
	});
	return Buffer.from(
		zipSync(Object.fromEntries(Object.entries(files).map(([path, xml]) => [path, strToU8(xml)])))
	);
}
