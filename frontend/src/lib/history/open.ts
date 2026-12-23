import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { leaveThen } from '#lib/leave.ts';
import { origin } from '#lib/nav.ts';
import { searchOf, type Filter } from './filter.ts';
import { stopHistory } from './history.svelte.ts';

/** The ways between the history and its stops on the desktop, where both are on the screen. The filter goes along. */

const LIST = '/history';
const STOP = '/history/[id]';

export const stopHref = (id: string): string =>
	resolve(STOP, { id }) + searchOf(stopHistory.filter);

/** The filter was changed while a stop was open: the entry of the list still has the old one. */
let moved = false;

/** A stop in the sheet. However many are shown one after the other, it is one step in the browser's history. */
export function openStop(id: string): void {
	leaveThen(() => {
		const walking = page.route.id === STOP;
		if (walking && page.params.id === id) return;
		if (!walking) moved = false;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above
		void goto(stopHref(id), { replace: walking, reset: false });
	});
}

/** Closes the sheet: back to the table, wherever the stop was opened from. */
export function closeStop(): void {
	if (origin() === LIST && !moved) history.back();
	else {
		moved = false;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved here
		void goto(resolve(LIST) + searchOf(stopHistory.filter), { replace: true, reset: false });
	}
}

/**
 * Shows other stops and keeps the filter in the address. The first change is a step of its own, so "Back" leads to the
 * whole history; the next ones take its place.
 */
export function chooseFilter(filter: Filter): void {
	void stopHistory.choose(filter);
	const onStop = page.route.id === STOP;
	if (onStop) moved = true;
	// A form or a question is a step on top of the page, which cannot be replaced; the address follows with the next step.
	if (Object.keys(page.state).length > 0) return;
	const target = page.url.pathname + searchOf(filter);
	if (target === page.url.pathname + page.url.search) return;
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address
	void goto(target, { replace: onStop || page.url.search !== '', reset: false });
}
