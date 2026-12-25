import { readCsv } from './csv.ts';
import { readOds, wantedOfOds } from './ods.ts';
import { limits, ReadError, type Table } from './table.ts';
import { readXlsx, wantedOfXlsx } from './xlsx.ts';
import { unpack } from './zip.ts';

const startsWith = (bytes: Uint8Array, ...signs: number[]): boolean =>
	signs.every((sign, i) => bytes[i] === sign);

/** An Excel file with a password is wrapped into the same container as the old XLS. */
function isEncrypted(bytes: Uint8Array): boolean {
	const name = [...'EncryptedPackage'].flatMap((letter) => [letter.charCodeAt(0), 0]);
	for (let at = bytes.indexOf(name[0]); at !== -1; at = bytes.indexOf(name[0], at + 1)) {
		if (name.every((byte, i) => bytes[at + i] === byte)) return true;
	}
	return false;
}

/**
 * The tables of a file. The content decides what it is, not the name. Throws a `ReadError`. This is what runs in the
 * worker; `progress` is called again and again while it goes on.
 */
export function readTables(bytes: Uint8Array, progress: () => void = () => undefined): Table[] {
	if (bytes.length === 0) throw new ReadError('empty');
	if (bytes.length > limits.fileBytes) throw new ReadError('too_big');
	const tables = tablesOf(bytes, progress);
	const refused = tables.find((table) => table.refused)?.refused;
	if (refused && tables.every((table) => table.rows.length === 0)) throw new ReadError(refused);
	if (tables.every((table) => table.rows.length === 0)) throw new ReadError('empty');
	return tables;
}

function tablesOf(bytes: Uint8Array, progress: () => void): Table[] {
	if (startsWith(bytes, 0xd0, 0xcf, 0x11, 0xe0)) {
		throw new ReadError(isEncrypted(bytes) ? 'protected' : 'xls');
	}
	if (!startsWith(bytes, 0x50, 0x4b)) {
		// A PDF, or a web page that calls itself XLS.
		if (startsWith(bytes, 0x25, 0x50, 0x44, 0x46) || bytes[0] === 0x3c) {
			throw new ReadError('unsupported');
		}
		return [readCsv(bytes)];
	}
	const unpacked = unpack(bytes, (name) => wantedOfXlsx(name) || wantedOfOds(name), progress);
	const { names } = unpacked;
	if (names.has('xl/workbook.xml')) return readXlsx(unpacked, progress);
	if (names.has('content.xml') || names.has('encrypted-package')) {
		return readOds(unpacked, progress);
	}
	if ([...names].some((name) => name.endsWith('.iwa') || name === 'Index.zip')) {
		throw new ReadError('numbers');
	}
	throw new ReadError(unpacked.cut ? 'too_many_entries' : 'unsupported');
}
