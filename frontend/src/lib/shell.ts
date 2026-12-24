/** The four tabs; the add button in the middle leads to /add. */
export const tabPaths = ['/', '/history', '/stats', '/more'] as const;
export type TabPath = (typeof tabPaths)[number];

/** Pages below a tab, which keep the navigation. */
const parents: Record<string, TabPath> = {
	'/vehicles': '/more',
	'/settings': '/more',
	'/settings/export': '/more',
	'/settings/fields': '/more',
	'/prices': '/more',
	'/about': '/more',
	'/install': '/more',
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

/** Forms that take the whole window of a phone. On the desktop the sidebar stands beside them. */
const forms = ['/add', '/vehicles/new'];

/**
 * Whether a page shows the navigation (tab bar, or the sidebar on the desktop). Not without an account, and not on the
 * pages before the app starts (/login, /setup, /password, /invite); on the forms only as the sidebar.
 */
export function hasNavigation(path: string, signedIn: boolean, desktop = false): boolean {
	return (
		signedIn && (isTab(path) || parentOf(path) !== undefined || (desktop && forms.includes(path)))
	);
}

/** The pages that are sections of "More" on the desktop: its list stands beside them, and "More" opens on the vehicles. */
export const isSection = (path: string): boolean =>
	[
		'/more',
		'/vehicles',
		'/prices',
		'/settings',
		'/settings/fields',
		'/settings/export',
		'/install',
		'/about'
	].includes(path);

/** `aria-current` of a tab: `page` on the tab itself, `true` on a page below it. */
export function currentTab(tab: TabPath, path: string): 'page' | 'true' | undefined {
	if (tab === path) return 'page';
	return parentOf(path) === tab ? 'true' : undefined;
}
