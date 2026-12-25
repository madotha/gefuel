import { Inflate } from 'fflate';
import { limits, ReadError } from './table.ts';

/** The wanted entries of an archive, unpacked. */
export interface Unpacked {
	parts: Map<string, Uint8Array>;
	/** The names of the entries that were looked at. */
	names: Set<string>;
	/** There are more entries than were looked at. */
	cut: boolean;
}

const END = 0x06054b50;
const ENTRY = 0x02014b50;
const LOCAL = 0x04034b50;
/** So much at once: even the best packed data stays below 5 MB per step, and is counted after each. */
const STEP = 4096;

/**
 * Unpacks only the wanted entries. The list at the end of the archive says where they are, as for every spreadsheet
 * program; what it says about sizes is not trusted: unpacked bytes are counted, and the reading ends at the limit.
 * Every loop here goes forward through the file, so a malformed one cannot keep it busy. ZIP64 is for files above
 * 4 GB and is not read.
 */
export function unpack(
	bytes: Uint8Array,
	wanted: (name: string) => boolean,
	progress: () => void = () => undefined
): Unpacked {
	const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
	const damaged = () => new ReadError('damaged');
	const check = (at: number, size: number) => {
		if (at < 0 || at + size > bytes.length) throw damaged();
	};
	// The end record is followed by a comment of at most 65535 bytes.
	let end = bytes.length - 22;
	const last = Math.max(0, end - 0xffff);
	while (end >= last && view.getUint32(end, true) !== END) end -= 1;
	if (end < last) throw damaged();
	const count = view.getUint16(end + 10, true);
	let at = view.getUint32(end + 16, true);

	const parts = new Map<string, Uint8Array>();
	const names = new Set<string>();
	let all = 0;
	for (let entry = 0; entry < Math.min(count, limits.entries); entry += 1) {
		check(at, 46);
		if (view.getUint32(at, true) !== ENTRY) throw damaged();
		const flags = view.getUint16(at + 8, true);
		const method = view.getUint16(at + 10, true);
		const packed = view.getUint32(at + 20, true);
		const nameLength = view.getUint16(at + 28, true);
		const local = view.getUint32(at + 42, true);
		check(at + 46, nameLength);
		const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength));
		at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
		// Two entries of one name: programs do not agree which one counts.
		if (names.has(name)) throw damaged();
		names.add(name);
		if (!wanted(name)) continue;
		if (flags & 1) throw new ReadError('protected');
		check(local, 30);
		if (view.getUint32(local, true) !== LOCAL) throw damaged();
		const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
		check(start, packed);
		const part = inflate(
			bytes.subarray(start, start + packed),
			method,
			Math.min(limits.entryBytes, limits.allBytes - all),
			progress
		);
		all += part.length;
		parts.set(name, part);
	}
	return { parts, names, cut: count > limits.entries };
}

function inflate(
	packed: Uint8Array,
	method: number,
	most: number,
	progress: () => void
): Uint8Array {
	const tooMuch = () => new ReadError('too_much_content');
	if (method === 0) {
		if (packed.length > most) throw tooMuch();
		return packed;
	}
	if (method !== 8) throw new ReadError('damaged');
	const chunks: Uint8Array[] = [];
	let size = 0;
	const stream = new Inflate((chunk) => {
		size += chunk.length;
		if (size > most) throw tooMuch();
		chunks.push(chunk);
	});
	try {
		for (let at = 0; at === 0 || at < packed.length; at += STEP) {
			stream.push(packed.subarray(at, at + STEP), at + STEP >= packed.length);
			progress();
		}
	} catch (cause) {
		throw cause instanceof ReadError ? cause : new ReadError('damaged');
	}
	const whole = new Uint8Array(size);
	let at = 0;
	for (const chunk of chunks) {
		whole.set(chunk, at);
		at += chunk.length;
	}
	return whole;
}
