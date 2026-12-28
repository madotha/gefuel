import { onMount } from 'svelte';
import { afterNavigate, goto, onNavigate } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { turning, type Turning } from './motion/index.ts';
import { isTab, wayBy, wayTo, type TabPath } from './shell.ts';
import { desktop } from './ui/desktop.svelte.ts';

/**
 * The page each page was opened from, by path. Coming back to a page with the phone's back gesture (or the button of
 * the page above it) keeps the first answer: from the dashboard to the vehicles, to a vehicle, back to the vehicles, "Back" still
 * leads to the dashboard. In memory only: after a reload the pages fall back to their parent.
 */
const openedFrom: Record<string, string | undefined> = {};

/** The page this one was opened from, if it was opened inside the app. */
export const origin = (): string | undefined => openedFrom[page.url.pathname];

/** Pages before the app starts (src/lib/shell.ts): whoever is through with them does not go back there. */
const DONE = ['/login', '/password', '/setup', '/invite'];

export interface BackOptions {
	/** Pages below the tabs that may open this one, besides the tabs; `any`: every page of the app leads back to itself. */
	from?: string[] | 'any';
	/** Go to the parent in place of this page (a form that is done with), not on top of it. */
	replace?: boolean;
}

/**
 * The action of a page's "Back" button, which goes up one level. A page opened from a tab (dashboard, history,
 * costs, more) or a page in `from` steps back in the history, so that page is not stacked a second time and the
 * phone's back gesture stays in step with the button. Opened any other way (a link, a reload, the return from the
 * identity provider) it goes to `parent`. Call it while the component initialises.
 */
export function backTo(
	parent: TabPath | '/vehicles' | '/settings' | '/admin',
	{ from: others = [], replace = false }: BackOptions = {}
): () => void {
	afterNavigate(({ from, to, type, shallow }) => {
		const path = to?.url.pathname;
		const before = from?.url.pathname;
		// Something opened on the page, or the page's own filter changed: it is still the same page.
		if (path === undefined || shallow || path === before) return;
		if (type === 'popstate' && path in openedFrom) return;
		// From one entry to the next beside the table, each in place of the one before: they share the way back.
		const next = from?.route.id === '/history/[id]' && to?.route.id === '/history/[id]';
		openedFrom[path] = next && before !== undefined ? openedFrom[before] : before;
	});
	return () => {
		const opener = origin();
		const known = (path: string) =>
			others === 'any' ? !DONE.includes(path) : isTab(path) || others.includes(path);
		if (opener !== undefined && known(opener)) history.back();
		else void goto(resolve(parent), { replaceState: replace });
	};
}

/** The next page moves into its place (src/lib/motion/turn.ts). Call it once, while the root layout initialises. */
export function movePages(): void {
	let pages: Turning | undefined;
	onMount(() => {
		pages = turning();
		return pages.stop;
	});
	onNavigate((navigation) => {
		const from = navigation.from?.url.pathname;
		const to = navigation.to?.url.pathname;
		// A filter, a sheet, a selection: still the same page.
		if (from === undefined || to === undefined || from === to) return;
		if (navigation.type === 'popstate')
			pages?.leaving(wayBy(navigation.delta, from, to, desktop.current), navigation.event);
		else pages?.leaving(wayTo(from, to, desktop.current));
	});
	afterNavigate(() => pages?.arrived());
}
