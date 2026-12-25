import { m } from '#lib/paraglide/messages.js';
import { TabValue } from '#lib/session-store.ts';
import type { IconName } from '#lib/ui/icons.ts';

/** The pages of the administration, in their order: in the list of "More" on the desktop, on the page /admin on the phone. */
export const adminSections = [
	{ path: '/admin/users', icon: 'users', title: () => m.admin_users_section() },
	{ path: '/admin/access', icon: 'lock', title: () => m.admin_group_access() },
	{ path: '/admin/features', icon: 'settings', title: () => m.admin_group_features() },
	{ path: '/admin/map', icon: 'map', title: () => m.admin_map_title() },
	{ path: '/admin/instance', icon: 'home', title: () => m.admin_section() }
] as const satisfies { path: string; icon: IconName; title: () => string }[];

export type AdminPath = (typeof adminSections)[number]['path'];

const parse = (value: unknown): AdminPath | null =>
	adminSections.find(({ path }) => path === value)?.path ?? null;

/** The page a step-up at the provider started on. Kept as long as a step-up counts. */
export const adminPlace = new TabValue('gefuel.admin', 10, parse);

/** Right before the browser leaves for the provider. */
export function keepAdminPlace(path: string): void {
	const known = parse(path);
	if (known) adminPlace.keep(known);
	else adminPlace.drop();
}

/** The provider sends the browser back to /admin only: the page to go on with, if any. */
export function adminTarget(url: URL, kept: AdminPath | null): AdminPath | null {
	const back =
		url.searchParams.get('oidc') === 'reauthenticated' || url.searchParams.has('oidc_error');
	return url.pathname === '/admin' && back ? kept : null;
}
