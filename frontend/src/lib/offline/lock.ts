import { uuidv7 } from '#lib/uuid.ts';
import type { OfflineStore } from './store.ts';

/**
 * One sender at a time on this device: two tabs, or the installed app and a tab, share the outbox. The Web Locks API where
 * there is one, else a lease in IndexedDB that ends by itself when its tab dies. Neither is what keeps a stop from being
 * stored twice (that is its ID, checked by the server); they keep the tabs from working against each other.
 */
export type Turn<T> = { ran: true; value: T } | { ran: false };
export interface Lock {
	/** Runs `action` alone. Not its turn within `waitMs`: `ran` is false and nothing happened. */
	run<T>(action: () => Promise<T>, waitMs: number): Promise<Turn<T>>;
}

const NAME = 'gefuel-outbox';
/** Longer than one attempt can take (asking who is signed in and sending, with their time limits). */
export const LEASE_MS = 45_000;
const POLL_MS = 250;

/**
 * A lock goes with its tab, but a phone can freeze a tab in the middle of an attempt, for hours. `waitMs` is longer than an
 * attempt takes, so after it the lock is taken away; what the frozen tab does later changes nothing any more (`rev`).
 */
export const webLock = (locks: LockManager, name: string = NAME): Lock => ({
	async run(action, waitMs) {
		let started = false;
		try {
			const value = await locks.request(name, { signal: AbortSignal.timeout(waitMs) }, () => {
				started = true;
				return action();
			});
			return { ran: true, value };
		} catch (error) {
			if (started) throw error;
			return { ran: true, value: await locks.request(name, { steal: true }, action) };
		}
	}
});

export function leaseLock(
	store: Pick<OfflineStore, 'lease' | 'release'>,
	name: string = NAME,
	pause: (ms: number) => Promise<void> = (ms) => new Promise((done) => setTimeout(done, ms))
): Lock {
	return {
		async run(action, waitMs) {
			const owner = uuidv7();
			const until = Date.now() + waitMs;
			while (!(await store.lease(name, owner, LEASE_MS))) {
				if (Date.now() >= until) return { ran: false };
				await pause(POLL_MS);
			}
			try {
				return { ran: true, value: await action() };
			} finally {
				await store.release(name, owner).catch(() => undefined);
			}
		}
	};
}

export function deviceLock(store: OfflineStore): Lock {
	const locks = typeof navigator === 'undefined' ? undefined : navigator.locks;
	return locks ? webLock(locks) : leaseLock(store);
}
