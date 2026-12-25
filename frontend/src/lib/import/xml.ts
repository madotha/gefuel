import { ReadError } from './table.ts';

export interface XmlHandler {
	/** Names are as written, with their prefix. `attribute` is null for one that is not there. */
	open(name: string, attribute: (name: string) => string | null): void;
	close(name: string): void;
	text(text: string): void;
}

/** Spreadsheets nest a few levels. */
const DEEPEST = 200;
const FIXED: Record<string, string> = { lt: '<', gt: '>', amp: '&', quot: '"', apos: "'" };

const damaged = () => new ReadError('damaged');

/** The five fixed entities and the numeric ones; there are no others without a document type. */
function decode(text: string): string {
	if (!text.includes('&')) return text;
	return text.replace(/&([^&;]{0,10};)?/g, (_, name: string | undefined) => {
		const key = name?.slice(0, -1) ?? '';
		if (Object.hasOwn(FIXED, key)) return FIXED[key];
		const number = /^#(?:x([0-9a-f]{1,6})|(\d{1,7}))$/i.exec(key);
		const code = number ? (number[1] ? parseInt(number[1], 16) : Number(number[2])) : NaN;
		if (!(code > 0 && code <= 0x10ffff)) throw damaged();
		return String.fromCodePoint(code);
	});
}

/** The `>` of the tag that begins before `from`: one inside quotes does not count. */
function tagEnd(source: string, from: number): number {
	for (let at = from; at < source.length; at += 1) {
		const sign = source[at];
		if (sign === '>') return at;
		if (sign === '"' || sign === "'") {
			at = source.indexOf(sign, at + 1);
			if (at === -1) break;
		}
	}
	throw damaged();
}

function attributesOf(source: string): Map<string, string> {
	const found = new Map<string, string>();
	const pattern = /\s*([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/y;
	const length = source.trimEnd().length;
	while (pattern.lastIndex < length) {
		const match = pattern.exec(source);
		if (!match) throw damaged();
		found.set(match[1], decode(match[2] ?? match[3]));
	}
	return found;
}

/**
 * Goes through a document once, from the start to the end. A worker has no DOMParser, and this one cannot do what is
 * dangerous about XML: a document type or an entity anywhere ends the reading, and nothing is ever fetched.
 */
export function scanXml(bytes: Uint8Array, handler: XmlHandler): void {
	let source: string;
	try {
		source = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
	} catch {
		throw damaged();
	}
	if (/<!(?:doctype|entity)/i.test(source)) throw new ReadError('forbidden_xml');
	const open: string[] = [];
	const after = (mark: string, from: number): number => {
		const at = source.indexOf(mark, from);
		if (at === -1) throw damaged();
		return at;
	};
	let at = 0;
	for (;;) {
		const tag = source.indexOf('<', at);
		if (tag > at && open.length > 0) handler.text(decode(source.slice(at, tag)));
		if (tag === -1) break;
		if (source.startsWith('<!--', tag)) at = after('-->', tag + 4) + 3;
		else if (source.startsWith('<![CDATA[', tag)) {
			const end = after(']]>', tag + 9);
			handler.text(source.slice(tag + 9, end));
			at = end + 3;
		} else if (source[tag + 1] === '?') at = after('?>', tag + 2) + 2;
		else if (source[tag + 1] === '/') {
			const end = after('>', tag + 2);
			const name = source.slice(tag + 2, end).trimEnd();
			if (open.pop() !== name) throw damaged();
			handler.close(name);
			at = end + 1;
		} else {
			const end = tagEnd(source, tag + 1);
			const closed = source[end - 1] === '/';
			const inside = source.slice(tag + 1, closed ? end - 1 : end);
			const name = /^[^\s/<>=!"']+/.exec(inside)?.[0];
			if (!name) throw damaged();
			let attributes: Map<string, string> | null = null;
			handler.open(name, (key) => {
				attributes ??= attributesOf(inside.slice(name.length));
				return attributes.get(key) ?? null;
			});
			if (closed) handler.close(name);
			else if (open.push(name) > DEEPEST) throw damaged();
			at = end + 1;
		}
	}
	if (open.length > 0) throw damaged();
}
