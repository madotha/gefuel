// Finding out that a new version of the app is waiting, and activating it.
// Kept free of browser globals (they are passed in) so that it can be tested.

export interface WorkerLike {
	state: string;
	postMessage(message: unknown): void;
	addEventListener(type: 'statechange', listener: () => void): void;
}

export interface RegistrationLike {
	waiting: WorkerLike | null;
	installing: WorkerLike | null;
	addEventListener(type: 'updatefound', listener: () => void): void;
}

/**
 * Calls `onWaiting` with the worker of a new version as soon as there is one that waits for
 * permission to take over. The very first install is not an update: it has no controller.
 */
export function watchForUpdate(
	registration: RegistrationLike,
	hasController: () => boolean,
	onWaiting: (worker: WorkerLike) => void
): void {
	if (registration.waiting && hasController()) onWaiting(registration.waiting);
	const watch = (installing: WorkerLike | null) => {
		// Asked now, not when it is installed: the very first one takes over a few milliseconds later, and on a busy page
		// it is the controller itself by the time the event arrives.
		if (!installing || !hasController()) return;
		installing.addEventListener('statechange', () => {
			if (installing.state === 'installed') onWaiting(registration.waiting ?? installing);
		});
	};
	// It may have started to load before anybody listened: then there is no event for it any more.
	watch(registration.installing);
	registration.addEventListener('updatefound', () => watch(registration.installing));
}

/** The message the service worker listens for (see src/service-worker.ts). */
export const SKIP_WAITING = { type: 'SKIP_WAITING' } as const;
