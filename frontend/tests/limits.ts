import type { BrowserContext } from '@playwright/test';

/**
 * Signing in, confirming a password or code and opening an invitation share one limit: 10 requests at once, then one
 * more every 6 seconds. A test that needs many of them waits for its turn here instead of running into the limit.
 */
const STRICT =
	/^\/api\/v1\/(auth\/|me\/(password|reauthenticate|totp\/|oidc)|invitations\/(check|accept|join))/;
const MOST = 10;
const EVERY_MS = 6500;

// After a failed test Playwright goes on in a new process, which knows nothing of the requests
// before: it starts with none left, so that one failure does not cause a second one.
let left = Number(process.env.TEST_WORKER_INDEX ?? 0) > 0 ? 0 : MOST;
let at = Date.now();

function refill(): void {
	const now = Date.now();
	left = Math.min(MOST, left + (now - at) / EVERY_MS);
	at = now;
}

/** Counts the limited requests of a browser context. */
export function countStrict(context: BrowserContext): void {
	context.on('request', (request) => {
		if (!STRICT.test(new URL(request.url()).pathname) || request.method() === 'GET') return;
		refill();
		left -= 1;
	});
}

/** Counts requests that no page sends (freshInstance, signedIn). */
export function usedStrict(count: number): void {
	refill();
	left -= count;
}

/** Waits until `count` more of them are allowed. */
export async function roomFor(count: number): Promise<void> {
	refill();
	if (left < count) await new Promise((done) => setTimeout(done, (count - left) * EVERY_MS));
}

/**
 * Everything else: 300 requests at once for one session, then five more every second. Test files whose tests share a session count
 * along, and sign in again before it gets tight: a new session has all of them again. A fast machine gets there in half a minute.
 */
const GENERAL = 300;
/** What the longest test needs, with some to spare. */
const TIGHT = 140;
let general = GENERAL;
let since = Date.now();
const counted = new WeakSet<BrowserContext>();

function refillGeneral(): void {
	const now = Date.now();
	general = Math.min(GENERAL, general + (now - since) / 200);
	since = now;
}

/** Counts the requests of a context that uses the shared session. */
export function countGeneral(context: BrowserContext): void {
	if (counted.has(context)) return;
	counted.add(context);
	context.on('request', (request) => {
		if (!new URL(request.url()).pathname.startsWith('/api/')) return;
		refillGeneral();
		general -= 1;
	});
}

/** The shared session should be given up for a new one. */
export function sessionTight(): boolean {
	refillGeneral();
	return general < TIGHT;
}

/** Right after signing in again. */
export function sessionFresh(): void {
	general = GENERAL;
	since = Date.now();
}
