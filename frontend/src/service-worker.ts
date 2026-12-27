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
/**
 * The map's program, fonts and symbols (lib/map): some hundred KB that most people never need. They are loaded when the
 * map is opened, by the browser alone.
 */
const ofTheMap = (path: string) =>
	path.startsWith('/map/') ||
	/^\/_app\/immutable\/assets\/.*(\.m?js|maplibre-gl.*\.css)$/.test(path);
const PRECACHE = [
	SHELL,
	...[...immutable, ...assets].map(absolute).filter((path) => !ofTheMap(path))
];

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

/**
 * The shell is kept with its headers, and an admin can change them (the live map of OpenStreetMap, the server's
 * security.rs). So it is fetched again now and then, and replaces the copy only when it is the same page: that of a new
 * version belongs to a new worker.
 */
async function renewShell(): Promise<void> {
	try {
		const cache = await caches.open(CACHE);
		const [kept, fresh] = await Promise.all([
			cache.match(SHELL),
			fetch(new Request(SHELL, { cache: 'reload' }))
		]);
		if (!kept || !cacheable(fresh)) return;
		const [before, now] = await Promise.all([kept.text(), fresh.clone().text()]);
		if (before === now) await cache.put(SHELL, fresh);
	} catch {
		// No connection: the copy stays.
	}
}

worker.addEventListener('message', (event) => {
	if (event.data?.type === 'SKIP_WAITING') void worker.skipWaiting();
	if (event.data?.type === 'RENEW_SHELL')
		event.waitUntil(renewShell().then(() => event.ports[0]?.postMessage('done')));
});

/** The part of a message that is shown: the declarative format, which newer systems read by themselves (push/message.rs). */
interface Shown {
	title?: unknown;
	body?: unknown;
	lang?: unknown;
	tag?: unknown;
	navigate?: unknown;
}

/** A path of this app; anything else leads to its start. */
function ownPath(address: unknown): string {
	if (typeof address !== 'string') return '/';
	try {
		const url = new URL(address, worker.location.origin);
		return url.origin === worker.location.origin ? url.pathname + url.search : '/';
	} catch {
		return '/';
	}
}

const windows = () => worker.clients.matchAll({ type: 'window', includeUncontrolled: true });

worker.addEventListener('push', (event) => {
	let shown: Shown = {};
	try {
		shown = (event.data?.json() as { notification?: Shown } | null)?.notification ?? {};
	} catch {
		// Not ours. Something has to be shown all the same, or the browser ends the subscription.
	}
	const text = (value: unknown) => (typeof value === 'string' ? value : undefined);
	event.waitUntil(
		Promise.all([
			worker.registration.showNotification(text(shown.title) ?? 'Gefuel', {
				body: text(shown.body),
				lang: text(shown.lang),
				tag: text(shown.tag),
				icon: '/icon-192.png',
				data: ownPath(shown.navigate)
			}),
			// The number on the bell of an open app.
			windows().then((open) => open.forEach((client) => client.postMessage({ type: 'PUSHED' })))
		])
	);
});

worker.addEventListener('notificationclick', (event) => {
	event.notification.close();
	const path = ownPath(event.notification.data);
	event.waitUntil(
		(async () => {
			const [client] = await windows();
			if (!client) return void (await worker.clients.openWindow(path));
			// The open app goes there itself: a form that is not saved asks first.
			await client.focus().catch(() => undefined);
			client.postMessage({ type: 'OPEN', path });
		})()
	);
});

worker.addEventListener('fetch', (event) => {
	const { request } = event;
	if (request.method !== 'GET') return;
	const url = new URL(request.url);
	if (url.origin !== worker.location.origin || isApi(url.pathname)) return;

	if (request.mode === 'navigate' && !isFile(url.pathname)) {
		// Every app route is the one shell page, as on the server. The copy answers, and is renewed for the next time.
		event.waitUntil(renewShell());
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
