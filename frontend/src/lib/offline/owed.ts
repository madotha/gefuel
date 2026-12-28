import { api, ApiError, failureOf, type Failure } from '#lib/api/client.ts';

/**
 * Signing out has to reach the server: the session is in a cookie that no script can remove, so without a connection it stays
 * valid. This device then remembers that a sign-out is owed (whose, and nothing secret), and until the server has heard of it nobody is
 * let in with that session: the start of the app (routes/+layout.ts) sends it before it asks who is signed in.
 *
 * A sign-in pays the debt: the server ends the session that the browser had before. It must never be ended by the old sign-out itself,
 * so the two run one after the other, in all tabs together.
 */
const KEY = 'gefuel.sign-out-owed';
const LOCK = 'gefuel-sign-out';
/** Longer than settling takes: two requests with their time limits. */
const WAIT_MS = 25_000;

interface Owed {
	/** Whose session it was; null: not known. */
	user: string | null;
}

/** Only for a device that stores nothing: it lasts as long as the tab. */
let unstored: Owed | null = null;

function owed(): Owed | null {
	let text: string | null = null;
	try {
		text = localStorage.getItem(KEY);
	} catch {
		// No storage.
	}
	if (text === null) return unstored;
	try {
		const { user } = JSON.parse(text) as { user?: unknown };
		return { user: typeof user === 'string' ? user : null };
	} catch {
		// Not readable: something is owed all the same.
		return { user: null };
	}
}

function paid(): void {
	unstored = null;
	try {
		localStorage.removeItem(KEY);
	} catch {
		// Nothing was stored then.
	}
}

/** Somebody signs out. Call it before anything else: the app may be closed at any moment. */
export function oweSignOut(user: string | null): void {
	try {
		localStorage.setItem(KEY, JSON.stringify({ user }));
	} catch {
		unstored = { user };
	}
}

export const signOutOwed = (): boolean => owed() !== null;

/** Alone among all tabs. `late`: another tab has not finished in time. */
async function alone<T>(action: () => Promise<T>, late: () => Promise<T>): Promise<T> {
	const locks = typeof navigator === 'undefined' ? undefined : navigator.locks;
	if (!locks) return action();
	let started = false;
	try {
		return await locks.request(LOCK, { signal: AbortSignal.timeout(WAIT_MS) }, () => {
			started = true;
			return action();
		});
	} catch (error) {
		if (started) throw error;
		return late();
	}
}

/** Somebody else has the session by now: they signed in without this debt being known. */
async function isOthers(user: string): Promise<boolean> {
	try {
		return (await api.me()).id !== user;
	} catch (caught) {
		// Must change the password first: it is a session all the same, and it has to end.
		if (failureOf(caught).kind === 'password_change_required') return false;
		throw caught;
	}
}

async function settle(atOnce = false): Promise<Failure | null> {
	const debt = owed();
	// Another tab was faster.
	if (debt === null) return null;
	try {
		if (atOnce || debt.user === null || !(await isOthers(debt.user))) await api.logout();
	} catch (caught) {
		const failure = failureOf(caught);
		// There is no session any more: that is what was wanted.
		if (failure.kind !== 'unauthorized') return failure;
	}
	paid();
	return null;
}

let running: Promise<Failure | null> | null = null;

/**
 * Tells the server of a sign-out it has not heard of. Null: nothing is owed (any more). Else why it is still open, and the session
 * that the browser may have must not be used. `atOnce`: right in the tap on "Sign out", which means whoever is signed in.
 */
export function settleSignOut(atOnce = false): Promise<Failure | null> {
	if (!signOutOwed()) return Promise.resolve(null);
	running ??= alone(
		() => settle(atOnce),
		async () => ({ kind: 'network' as const })
	).finally(() => (running = null));
	return running;
}

/** Signs in with a request of this app. When it succeeds, the server has ended the session from before with it. */
export function signingIn<T>(action: () => Promise<T>): Promise<T> {
	const signIn = async () => {
		const answer = await action();
		paid();
		return answer;
	};
	return alone(signIn, signIn);
}

/**
 * Starts a sign-in at the identity provider. It ends on a new page, which cannot tell a new session from the old one: so what is owed
 * is settled before, or it does not start.
 */
export function leavingToSignIn<T>(action: () => Promise<T>): Promise<T> {
	return alone(
		async () => {
			const left = await settle();
			if (left !== null) throw new ApiError(left);
			return action();
		},
		async () => {
			throw new ApiError({ kind: 'network' });
		}
	);
}
