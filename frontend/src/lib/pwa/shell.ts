/** The message the service worker listens for (see src/service-worker.ts). */
export const RENEW_SHELL = 'RENEW_SHELL';

/**
 * Loads the app's page again with the headers the server sends now. The service worker keeps the page together with its
 * headers, and they say from where the map's picture may come: a plain reload would bring the old ones back.
 */
export async function reloadFresh(): Promise<void> {
	const worker = 'serviceWorker' in navigator ? navigator.serviceWorker.controller : null;
	if (worker) {
		const { port1, port2 } = new MessageChannel();
		await new Promise<void>((done) => {
			port1.onmessage = () => done();
			// An older worker does not answer.
			setTimeout(done, 5000);
			worker.postMessage({ type: RENEW_SHELL }, [port2]);
		});
	}
	location.reload();
}
