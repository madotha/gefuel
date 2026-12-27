import type { Failure, Me } from './api/client.ts';

/** Pages of the first-run flow and the login. */
export type Gate = '/' | '/login' | '/password' | '/setup';

/** Pages for visitors without an account: the invitation page. */
const PUBLIC = new Set(['/invite']);

/**
 * Where the app should be, given the account (or why there is none). Convenience only: the
 * server decides what each session may do. Returns null to stay on `path`.
 */
export function gate(path: string, me: Me | null, failure: Failure | null): Gate | null {
	let target: Gate | null = null;
	// The link in a mail works for everybody, in whatever state their account is.
	if (path === '/unsubscribe') return null;
	if (me) {
		if (me.must_change_password) target = '/password';
		else if (me.setup_pending) target = path === '/setup' ? null : '/setup';
		else if (path === '/login' || path === '/password' || path === '/setup') target = '/';
		else if ((path === '/admin' || path.startsWith('/admin/')) && !me.is_admin) target = '/';
	} else if (PUBLIC.has(path)) {
		// The invitation page works without a session.
	} else if (failure?.kind === 'unauthorized') {
		target = '/login';
	} else if (failure?.kind === 'password_change_required') {
		target = '/password';
	}
	return target === path ? null : target;
}
