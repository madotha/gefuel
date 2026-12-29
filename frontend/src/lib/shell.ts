import type { Way } from './motion/index.ts';

/** The four tabs; the add button in the middle opens the form for a new stop over the page. */
export const tabPaths = ['/', '/history', '/costs', '/more'] as const;
export type TabPath = (typeof tabPaths)[number];

/** Pages below a tab, which keep the navigation. */
const parents: Record<string, TabPath> = {
	'/inbox': '/',
	'/stats/all': '/',
	'/stats/consumption': '/',
	'/stats/fuel-costs': '/',
	'/stats/price': '/',
	'/stats/stops': '/',
	'/stats/distance': '/',
	'/stats/savings': '/',
	'/stats/stations': '/',
	'/costs/plans': '/costs',
	'/costs/contracts': '/costs',
	'/costs/parts': '/costs',
	'/vehicles': '/more',
	'/settings': '/more',
	'/settings/import': '/more',
	'/settings/export': '/more',
	'/settings/fields': '/more',
	'/settings/board': '/more',
	'/prices': '/more',
	'/stations': '/more',
	'/about': '/more',
	'/install': '/more',
	'/admin': '/more'
};

/** The tab a page lies below, if any: also the page of every stop, cost and vehicle, but not the form for a new vehicle. */
function parentOf(path: string): TabPath | undefined {
	if (/^\/history\/[^/]+$/.test(path)) return '/history';
	if (/^\/vehicles\/(?!new$)[^/]+$/.test(path)) return '/more';
	if (/^\/admin\/(users|access|features|map|instance)$/.test(path)) return '/more';
	return parents[path];
}

export const isTab = (path: string): path is TabPath =>
	(tabPaths as readonly string[]).includes(path);

/** Forms that take the whole window of a phone. On the desktop the sidebar stands beside them. */
const forms = ['/vehicles/new'];

/** The address of the form for a new stop: about to be the dashboard with the form over it (src/routes/add). */
const ADD = '/add';

/**
 * Whether a page shows the navigation (tab bar, or the sidebar on the desktop). Not without an account, and not on the
 * pages before the app starts (/login, /setup, /password, /invite); on the forms only as the sidebar.
 */
export function hasNavigation(path: string, signedIn: boolean, desktop = false): boolean {
	return (
		signedIn &&
		(isTab(path) ||
			path === ADD ||
			parentOf(path) !== undefined ||
			(desktop && forms.includes(path)))
	);
}

/** The pages that are sections of "More" on the desktop: its list stands beside them, and "More" opens on the vehicles. */
export const isSection = (path: string): boolean =>
	(path.startsWith('/admin/') && parentOf(path) !== undefined) ||
	[
		'/more',
		'/vehicles',
		'/prices',
		'/settings',
		'/settings/fields',
		'/settings/board',
		'/settings/import',
		'/settings/export',
		'/install',
		'/about',
		'/admin'
	].includes(path);

/** `aria-current` of a tab: `page` on the tab itself, `true` on a page below it. */
export function currentTab(tab: TabPath, path: string): 'page' | 'true' | undefined {
	if (tab === path) return 'page';
	return parentOf(path) === tab ? 'true' : undefined;
}

/** The pages a page lies below, the nearest last; none for the pages beside each other. Null: before the app starts. */
function above(path: string, wide: boolean): string[] | null {
	if (isTab(path) || path === ADD) return [];
	// On the desktop a stop is open beside the table, and the sections of "More" beside its list.
	if (wide && (parentOf(path) === '/history' || isSection(path))) return [];
	if (/^\/vehicles\/[^/]+$/.test(path)) return ['/more', '/vehicles'];
	const tab = parentOf(path);
	if (tab === undefined) return null;
	if (path.startsWith('/admin/')) return [tab, '/admin'];
	return path.startsWith('/settings/') ? [tab, '/settings'] : [tab];
}

/**
 * How the page `to` comes in after `from`. Deeper than before: `in`. Up to a page it lies below: `out`. Anything else only fades:
 * another tab, a page of another area, signing in and out. Null: the page stays (a stop or cost beside the desktop's table).
 */
export function wayTo(from: string, to: string, wide: boolean): Way | null {
	const table = (path: string) => path === '/history' || parentOf(path) === '/history';
	if (from === to || (wide && table(from) && table(to))) return null;
	const [before, after] = [above(from, wide), above(to, wide)];
	if (before === null || after === null) return 'across';
	if (after.length > before.length) return 'in';
	return before.includes(to) ? 'out' : 'across';
}

/** A step in the browser's history. Back is the way that led here, turned around: also from a stop to the dashboard. */
export function wayBy(delta: number, from: string, to: string, wide: boolean): Way | null {
	if (delta >= 0) return wayTo(from, to, wide);
	const way = wayTo(to, from, wide);
	if (way === 'in') return 'out';
	return way === 'out' ? 'in' : way;
}
