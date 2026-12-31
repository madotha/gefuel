import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { NO_FILTER, searchOf } from '#lib/history/filter.ts';
import { leaveThen } from '#lib/leave.ts';
import { openAdd } from '#lib/stops/adding.svelte.ts';
import { pathOf, type Entry } from './entries.ts';
import { reveal } from './reveal.ts';
import { search } from './search.svelte.ts';

/** Goes where an entry leads. A form that is open closes first, and may ask. */
export function follow(entry: Entry, wide: boolean): void {
	if (entry.action === 'add') return void openAdd(null, 'fuel');
	if (entry.action === 'keys') {
		search.keys = true;
		return;
	}
	const path = pathOf(entry, wide);
	if (path === undefined) return;
	leaveThen(async () => {
		const to = resolve(path);
		if (page.url.pathname !== to) await goto(to);
		// Not when the way there was given up, or led elsewhere.
		if (entry.anchor && page.url.pathname === to) reveal(entry.anchor);
	});
}

/** What was typed is no setting: the history searches the fuel stops for it. */
export function searchHistory(text: string): void {
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved here
	leaveThen(() => void goto(resolve('/history') + searchOf({ ...NO_FILTER, text })));
}
