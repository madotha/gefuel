/** The four tabs; the add button in the middle leads to /add. */
export const tabPaths = ['/', '/history', '/stats', '/more'] as const;
export type TabPath = (typeof tabPaths)[number];

/** Pages below a tab, which keep the navigation. */
const parents: Record<string, TabPath> = {
	'/vehicles': '/more',
	'/settings': '/more',
	'/prices': '/more',
	'/about': '/more',
	'/admin': '/more'
};

/** The tab a page lies below, if any: also every stop's and vehicle's page, but not the form for a new vehicle. */
function parentOf(path: string): TabPath | undefined {
	if (/^\/history\/[^/]+$/.test(path)) return '/history';
	if (/^\/vehicles\/(?!new$)[^/]+$/.test(path)) return '/more';
	return parents[path];
}

export const isTab = (path: string): path is TabPath =>
	(tabPaths as readonly string[]).includes(path);

/**
 * Whether a page shows the navigation (tab bar, or side navigation on wide screens). Not without an account, and not
 * on the forms (/add, /vehicles/new) and the pages before the app starts (/login, /setup, /password, /invite).
 */
export function hasNavigation(path: string, signedIn: boolean): boolean {
	return signedIn && (isTab(path) || parentOf(path) !== undefined);
}

/** `aria-current` of a tab: `page` on the tab itself, `true` on a page below it. */
export function currentTab(tab: TabPath, path: string): 'page' | 'true' | undefined {
	if (tab === path) return 'page';
	return parentOf(path) === tab ? 'true' : undefined;
}
