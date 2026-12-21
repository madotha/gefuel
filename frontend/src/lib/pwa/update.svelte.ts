import { SKIP_WAITING, watchForUpdate, type WorkerLike } from './update.ts';

/** `waiting` is set while a new version of the app waits to take over. */
export const update: { waiting: WorkerLike | null } = $state({ waiting: null });

let started = false;

/** Starts watching for new versions of the app; call once when the app is open. */
export function startUpdateWatch(): void {
	if (started || !('serviceWorker' in navigator)) return;
	started = true;
	const container = navigator.serviceWorker;
	void (async () => {
		// SvelteKit registers the worker when the app starts; on the very first visit that
		// may not have happened yet, so wait for it.
		const registration = (await container.getRegistration()) ?? (await container.ready);
		watchForUpdate(
			registration,
			() => container.controller !== null,
			(worker) => (update.waiting = worker)
		);
		// Look for a new version when the app comes back to the foreground.
		document.addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'visible') void registration.update().catch(() => undefined);
		});
	})();
}

/** Lets the waiting version take over, then reloads. Called when the person taps "Reload". */
export function applyUpdate(): void {
	const waiting = update.waiting;
	if (!waiting) return;
	navigator.serviceWorker.addEventListener('controllerchange', () => location.reload(), {
		once: true
	});
	waiting.postMessage(SKIP_WAITING);
}
