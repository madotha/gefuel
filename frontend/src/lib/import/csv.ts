import { Budget, limits, ReadError, TableBuilder, textCell, type Table } from './table.ts';

const DELIMITERS = [';', ',', '\t'];
/** So many lines decide about the delimiter. */
const PROBE = 200;

/** UTF-8 when it is that without a mistake, else what Windows programs in the west write. */
export function decodeText(bytes: Uint8Array): string {
	const utf16 = { 0xfeff: 'utf-16be', 0xfffe: 'utf-16le' }[(bytes[0] << 8) | bytes[1]];
	if (utf16) return new TextDecoder(utf16).decode(bytes);
	try {
		// Takes the byte order mark away, too.
		return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
	} catch {
		return new TextDecoder('windows-1252').decode(bytes);
	}
}

/** The records of a CSV file as RFC 4180 describes them; line ends may be of any kind. `most`: stop after so many. */
export function parseCsv(text: string, delimiter: string, most = Infinity): string[][] {
	const records: string[][] = [];
	let record: string[] = [];
	let at = 0;
	while (at < text.length && records.length < most) {
		let field = '';
		if (text[at] === '"') {
			for (;;) {
				const end = text.indexOf('"', at + 1);
				if (end === -1) throw new ReadError('csv_quotes');
				field += text.slice(at + 1, end);
				at = end + 1;
				if (text[at] !== '"') break;
				field += '"';
			}
			if (at < text.length && ![delimiter, '\r', '\n'].includes(text[at])) {
				throw new ReadError('csv_quotes');
			}
		} else {
			const start = at;
			while (at < text.length && ![delimiter, '\r', '\n'].includes(text[at])) at += 1;
			field = text.slice(start, at);
		}
		record.push(field);
		if (text[at] === delimiter) {
			at += 1;
			// A delimiter at the very end: one more field, an empty one.
			if (at < text.length) continue;
			record.push('');
		} else if (text[at] === '\r' && text[at + 1] === '\n') at += 2;
		else at += 1;
		records.push(record);
		record = [];
	}
	return records;
}

/** The delimiter that gives the most lines the same number of columns, and of these the one with the most columns. */
function delimiterOf(text: string): string {
	let best = { delimiter: ',', share: 0, columns: 1 };
	let broken: unknown = null;
	for (const delimiter of DELIMITERS) {
		let records: string[][];
		try {
			records = parseCsv(text, delimiter, PROBE).filter((record) => record.some(Boolean));
		} catch (cause) {
			broken = cause;
			continue;
		}
		const counts = new Map<number, number>();
		for (const { length } of records) counts.set(length, (counts.get(length) ?? 0) + 1);
		const [columns, lines] = [...counts]
			.filter(([length]) => length > 1)
			.sort((a, b) => b[1] - a[1] || b[0] - a[0])[0] ?? [1, 0];
		const share = lines / records.length;
		if (share > best.share || (share === best.share && columns > best.columns)) {
			best = { delimiter, share, columns };
		}
	}
	// Read as a single column a broken quote would go unnoticed.
	if (broken && best.columns === 1) throw broken;
	return best.delimiter;
}

export function readCsv(bytes: Uint8Array): Table {
	let text = decodeText(bytes);
	if (text.includes('\0')) throw new ReadError('unsupported');
	// A line for Excel only; it does not belong to the table.
	const told = /^sep=(.)\r?\n/i.exec(text);
	if (told) text = text.slice(told[0].length);
	const builder = new TableBuilder(new Budget());
	parseCsv(text, told?.[1] ?? delimiterOf(text), limits.rows + 1).forEach((record, row) =>
		record.forEach((field, column) => builder.put(row, column, textCell(field)))
	);
	return builder.build('');
}
