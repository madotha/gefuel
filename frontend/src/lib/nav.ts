import { afterNavigate, goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { isTab, type TabPath } from './shell.ts';

/**
 * The page each page was opened from, by path. Coming back to a page with the phone's back gesture (or the button of
 * the page above it) keeps the first answer: from the dashboard to the vehicles, to a vehicle, back to the vehicles, "Back" still
 * leads to the dashboard. In memory only: after a reload the pages fall back to their parent.
 */
const openedFrom: Record<string, string | undefined> = {};

/** The page this one was opened from, if it was opened inside the app. */
export const origin = (): string | undefined => openedFrom[page.url.pathname];

export interface BackOptions {
	/** Pages below the tabs that may open this one, besides the tabs. */
	from?: string[];
	/** Go to the parent in place of this page (a form that is done with), not on top of it. */
	replace?: boolean;
}

/**
 * The action of a page's "Back" button, which goes up one level. A page opened from a tab (dashboard, history,
 * statistics, more) or a page in `from` steps back in the history, so that page is not stacked a second time and the
 * phone's back gesture stays in step with the button. Opened any other way (a link, a reload, the return from the
 * identity provider) it goes to `parent`. Call it while the component initialises.
 */
export function backTo(
	parent: TabPath | '/vehicles',
	{ from: others = [], replace = false }: BackOptions = {}
): () => void {
	afterNavigate(({ from, to, type }) => {
		const path = to?.url.pathname;
		if (path === undefined || (type === 'popstate' && path in openedFrom)) return;
		openedFrom[path] = from?.url.pathname;
	});
	return () => {
		const opener = origin();
		if (opener !== undefined && (isTab(opener) || others.includes(opener))) history.back();
		else void goto(resolve(parent), { replaceState: replace });
	};
}
