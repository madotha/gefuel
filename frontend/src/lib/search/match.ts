import type { Entry } from './entries.ts';

/** "Übersicht" and "uebersicht" are the same, and so are "é" and "e". */
export const fold = (text: string): string =>
	text
		.toLowerCase()
		.replaceAll('ä', 'ae')
		.replaceAll('ö', 'oe')
		.replaceAll('ü', 'ue')
		.replaceAll('ß', 'ss')
		.normalize('NFD')
		.replace(/\p{M}/gu, '');

const wordsOf = (text: string): string[] =>
	fold(text.normalize('NFC')).match(/[\p{L}\p{N}]+/gu) ?? [];

/**
 * The entries that have every typed word at the start of one of their own words. First those whose title starts with the first word, then those that
 * have it in the title; beyond that they keep their order.
 */
export function find(entries: readonly Entry[], typed: string): Entry[] {
	const wanted = wordsOf(typed);
	if (wanted.length === 0) return [];
	const starts = (words: string[], start: string) => words.some((word) => word.startsWith(start));
	const ranked: { entry: Entry; rank: number }[] = [];
	for (const entry of entries) {
		const title = wordsOf(entry.title());
		const all = [...title, ...wordsOf(entry.words), ...wordsOf(entry.hint?.() ?? '')];
		if (!wanted.every((word) => starts(all, word))) continue;
		const rank = title[0]?.startsWith(wanted[0])
			? 0
			: wanted.every((word) => starts(title, word))
				? 1
				: 2;
		ranked.push({ entry, rank });
	}
	return ranked.sort((a, b) => a.rank - b.rank).map(({ entry }) => entry);
}
