import { tick } from 'svelte';
import { pushState as push } from '$app/navigation';
import { navigating, page } from '$app/state';

/** The step that waits, so that a second tap on the same thing does not add it twice. */
let waiting = '';

/**
 * Adds a step on top of the page (a sheet, a form, a mode) that "Back" takes away again: SvelteKit's `pushState`, which
 * every component calls through here. A page can be seen and tapped a moment before its change is finished, and the end of the change would
 * take such a step away: so that one waits for it. A tap on a page that is gone by then does nothing.
 */
export async function pushState(url: '', state: App.PageState): Promise<void> {
	const change = navigating.complete;
	if (change) {
		const { pathname } = page.url;
		const wanted = JSON.stringify(state);
		if (wanted === waiting) return;
		waiting = wanted;
		await change.catch(() => undefined);
		await tick();
		waiting = '';
		if (page.url.pathname !== pathname) return;
	}
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- always the page's own address
	await push(url, state);
}
