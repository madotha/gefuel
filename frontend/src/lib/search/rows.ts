import { m } from '#lib/paraglide/messages.js';
import type { IconName } from '#lib/ui/icons.ts';
import { entriesFor, firstIds, placeOf, type Entry, type Seen } from './entries.ts';
import { follow, searchHistory } from './follow.ts';
import { find } from './match.ts';

/** One line of the search, in the window of the desktop as on the page of the phone. */
export interface Row {
	id: string;
	icon: IconName;
	title: string;
	detail?: string;
	go: () => void;
}

export interface Found {
	rows: Row[];
	/** Something is typed that no entry has: the one row then leads to the history. */
	none: boolean;
}

/** `first`: what an empty search shows. */
export function rowsFor(typed: string, seen: Seen, wide: boolean, first = false): Found {
	const all = entriesFor(seen);
	const row = (entry: Entry): Row => ({
		id: entry.id,
		icon: entry.icon,
		title: entry.title(),
		detail: [placeOf(entry, wide), entry.hint?.()].filter(Boolean).join(' · ') || undefined,
		go: () => follow(entry, wide)
	});
	const text = typed.trim();
	if (text === '') {
		const start = first ? firstIds.flatMap((id) => all.filter((entry) => entry.id === id)) : [];
		return { rows: start.map(row), none: false };
	}
	const found = find(all, text);
	if (found.length > 0) return { rows: found.map(row), none: false };
	const history: Row = {
		id: 'in-history',
		icon: 'search',
		title: m.search_history(),
		detail: text,
		go: () => searchHistory(text)
	};
	return { rows: [history], none: true };
}

export const countText = ({ rows, none }: Found): string => {
	if (none) return m.search_none();
	return rows.length === 1 ? m.search_count_one() : m.search_count({ count: rows.length });
};
