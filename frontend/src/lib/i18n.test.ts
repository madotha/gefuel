import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

type Messages = Record<string, string>;

const dir = new URL('../../messages/', import.meta.url);
const load = (locale: string): Messages =>
	JSON.parse(readFileSync(new URL(`${locale}.json`, dir), 'utf8'));

// Message files: German is the base language, English the second; add new locales here.
const base = 'de';
const others = ['en'];

const keys = (messages: Messages) => Object.keys(messages).filter((k) => !k.startsWith('$'));
const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

describe('i18n key parity', () => {
	const reference = load(base);

	for (const locale of others) {
		const messages = load(locale);

		it(`${locale} has exactly the keys of ${base}`, () => {
			const missing = keys(reference).filter((k) => !(k in messages));
			const extra = keys(messages).filter((k) => !(k in reference));
			expect({ missing, extra }).toEqual({ missing: [], extra: [] });
		});

		it(`${locale} uses the same placeholders per key as ${base}`, () => {
			const differing = keys(reference)
				.filter((k) => k in messages)
				.filter((k) => placeholders(reference[k]).join() !== placeholders(messages[k]).join());
			expect(differing).toEqual([]);
		});

		it(`${locale} has no empty texts`, () => {
			expect(keys(messages).filter((k) => messages[k].trim() === '')).toEqual([]);
		});
	}
});
