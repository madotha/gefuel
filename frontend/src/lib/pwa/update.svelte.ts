import { SKIP_WAITING, watchForUpdate, type WorkerLike } from './update.ts';

/** `waiting` is set while a new version of the app waits to take over. */
export const update: { waiting: WorkerLike | null } = $state({ waiting: null });

let started = false;
let look: (() => Promise<unknown>) | null = null;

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
		look = () => registration.update().catch(() => undefined);
		// Look for a new version when the app comes back to the foreground.
		document.addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'visible') lookForUpdate();
		});
	})();
}

/** Asks for a new version; if there is one, `update.waiting` is set as soon as it is loaded. */
export function lookForUpdate(): void {
	void look?.();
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
