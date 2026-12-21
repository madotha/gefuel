// The service worker: keeps the app shell (index.html and the build's files) in a cache, so the
// app opens without a network. Nothing else is cached. Rules, in this order of importance:
//   1. `/api` is never cached and never answered by the worker, not even a failed request.
//   2. A response with `Cache-Control: no-store` is never put into a cache.
//   3. A new version waits until the app asks for it (message SKIP_WAITING): it never takes over
//      in the middle of a form.
import { version } from '$app/env';
import { assets, immutable } from '$app/manifest';
import { self as worker } from '$app/service-worker';

/** Every cache of this app starts with this prefix; old versions are removed on activation. */
const PREFIX = 'gefuel-shell-';
const CACHE = `${PREFIX}${version}`;
const SHELL = '/index.html';

/**
 * The shell, the build's own files (hashed code and styles) and the static files (icons, manifest).
 * The SvelteKit manifest lists paths relative to the root; the app lives at the root of its origin.
 */
const absolute = ({ path }: { path: string }) => `/${path.replace(/^\//, '')}`;
const PRECACHE = [SHELL, ...immutable.map(absolute), ...assets.map(absolute)];

function isApi(path: string): boolean {
	return path === '/api' || path.startsWith('/api/');
}

/** Like the server: paths with a file extension and `/_app/` are files, not app routes. */
function isFile(path: string): boolean {
	return path.startsWith('/_app/') || (path.split('/').pop() ?? '').includes('.');
}

function cacheable(response: Response): boolean {
	const control = response.headers.get('cache-control') ?? '';
	return response.ok && !/\bno-store\b/i.test(control);
}

worker.addEventListener('install', (event) => {
	event.waitUntil(
		(async () => {
			const cache = await caches.open(CACHE);
			await Promise.all(
				PRECACHE.map(async (path) => {
					// `reload`: the shell and the files of this very version, not an older copy
					// from the browser's HTTP cache.
					const response = await fetch(new Request(path, { cache: 'reload' }));
					if (!cacheable(response)) throw new Error(`not cacheable: ${path} (${response.status})`);
					await cache.put(path, response);
				})
			);
		})()
	);
});

worker.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			for (const key of await caches.keys()) {
				if (key.startsWith(PREFIX) && key !== CACHE) await caches.delete(key);
			}
			await worker.clients.claim();
		})()
	);
});

worker.addEventListener('message', (event) => {
	if (event.data?.type === 'SKIP_WAITING') void worker.skipWaiting();
});

worker.addEventListener('fetch', (event) => {
	const { request } = event;
	if (request.method !== 'GET') return;
	const url = new URL(request.url);
	if (url.origin !== worker.location.origin || isApi(url.pathname)) return;

	if (request.mode === 'navigate' && !isFile(url.pathname)) {
		// Every app route is the one shell page, as on the server.
		event.respondWith(
			caches.open(CACHE).then(async (cache) => (await cache.match(SHELL)) ?? fetch(request))
		);
		return;
	}
	if (PRECACHE.includes(url.pathname)) {
		event.respondWith(
			caches.open(CACHE).then(async (cache) => (await cache.match(url.pathname)) ?? fetch(request))
		);
	}
});
