import type { Page } from '@playwright/test';
import { checkPage, expect, test } from './fixtures.ts';

test.use({ serviceWorkers: 'allow' });

// Installable and offline-capable shell. These tests do not sign in, so they run on any database.

/** Waits until the service worker is active and controls this page (it claims on activation). */
async function controlled(page: Page): Promise<void> {
	await page.evaluate(() => navigator.serviceWorker.ready);
	await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
}

/** Every cached request URL and response header set, per cache. */
async function cacheContents(page: Page) {
	return page.evaluate(async () => {
		const found: { cache: string; path: string; control: string }[] = [];
		for (const name of await caches.keys()) {
			const cache = await caches.open(name);
			for (const request of await cache.keys()) {
				const response = await cache.match(request);
				found.push({
					cache: name,
					path: new URL(request.url).pathname,
					control: response?.headers.get('cache-control') ?? ''
				});
			}
		}
		return found;
	});
}

test('the manifest is linked, valid, and its icons exist', async ({ page, request }) => {
	await page.goto('/login');
	const href = await page.locator('link[rel="manifest"]').getAttribute('href');
	expect(href).toBe('/manifest.webmanifest');
	const response = await request.get(href ?? '');
	expect(response.status()).toBe(200);
	expect(response.headers()['content-type']).toContain('manifest+json');
	expect(response.headers()['cache-control']).toBe('no-cache');
	const manifest = await response.json();
	expect(manifest).toMatchObject({
		name: 'Gefuel',
		short_name: 'Gefuel',
		start_url: '/',
		scope: '/',
		display: 'standalone',
		lang: 'de',
		theme_color: '#007a7a'
	});
	expect(manifest.background_color).toMatch(/^#[0-9a-f]{6}$/i);

	const purposes = manifest.icons.map(
		(icon: { sizes: string; purpose: string }) => `${icon.sizes} ${icon.purpose}`
	);
	expect(purposes.sort()).toEqual([
		'192x192 any',
		'192x192 maskable',
		'512x512 any',
		'512x512 maskable'
	]);
	for (const icon of manifest.icons as { src: string; sizes: string; type: string }[]) {
		const file = await request.get(icon.src);
		expect(file.status(), icon.src).toBe(200);
		expect(file.headers()['content-type'], icon.src).toBe(icon.type);
		// The PNG header holds the real size: it must be what the manifest says.
		const bytes = await file.body();
		expect(`${bytes.readUInt32BE(16)}x${bytes.readUInt32BE(20)}`, icon.src).toBe(icon.sizes);
	}

	// The icons of the page itself (the favicon follows the browser's own theme, so two files), and the one theme
	// colour, which the script at the top of the page sets to the chosen theme.
	const linked = await page.evaluate(() =>
		[
			...document.querySelectorAll<HTMLLinkElement>(
				'link[rel="icon"], link[rel="apple-touch-icon"]'
			)
		].map((link) => new URL(link.href).pathname)
	);
	expect(linked.sort()).toEqual(['/apple-touch-icon.png', '/favicon-dark.svg', '/favicon.svg']);
	for (const path of linked) expect((await request.get(path)).status(), path).toBe(200);
	await expect(page.locator('meta[name="theme-color"]')).toHaveCount(1);
});

test('the service worker registers, is served as the rules say, and clears no-store', async ({
	page,
	request
}) => {
	await page.goto('/login');
	await controlled(page);
	const script = await request.get('/service-worker.js');
	expect(script.headers()['cache-control']).toBe('no-cache');
	expect(script.headers()['service-worker-allowed']).toBe('/');
	expect(script.headers()['content-type']).toContain('javascript');
	const scope = await page.evaluate(async () => (await navigator.serviceWorker.ready).scope);
	expect(scope).toBe(new URL('/', page.url()).href);
});

test('no /api response is ever in a cache, and the shell is', async ({ page }) => {
	await page.goto('/login');
	await controlled(page);
	// Use the app so that it makes API calls under the control of the worker.
	await page.reload();
	await expect(page.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	await page.evaluate(() => fetch('/api/v1/instance').then((r) => r.text()));

	const contents = await cacheContents(page);
	const paths = contents.map((entry) => entry.path);
	expect(paths).toContain('/index.html');
	expect(paths).toContain('/manifest.webmanifest');
	expect(paths.some((path) => path.startsWith('/_app/immutable/'))).toBe(true);
	expect(paths.filter((path) => path === '/api' || path.startsWith('/api/'))).toEqual([]);
	expect(contents.filter((entry) => /no-store/i.test(entry.control))).toEqual([]);
	// Only this app's own, versioned cache exists.
	expect([...new Set(contents.map((entry) => entry.cache))]).toHaveLength(1);
	expect(contents[0]?.cache).toMatch(/^gefuel-shell-/);
});

test('the app shell opens offline, and the API is not answered from a cache', async ({
	page,
	context,
	guard
}) => {
	// Failed requests while offline are expected.
	guard.allowFailedLoad(/^\/api\/v1\/(instance|me)$/, /^\/_app\/version\.json$/);
	await page.goto('/login');
	await controlled(page);
	await page.reload();
	await expect(page.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	// An API answer seen while online must not be served later.
	await page.evaluate(() => fetch('/api/v1/instance').then((r) => r.text()));

	await context.setOffline(true);
	try {
		await page.reload();
		// The shell starts; it says that the account could not be loaded (the API is offline).
		await expect(page.getByRole('button', { name: 'Erneut versuchen' })).toBeVisible();
		await page.goto('/some/deep/route');
		await expect(page.getByRole('button', { name: 'Erneut versuchen' })).toBeVisible();
		const outcome = await page.evaluate(() =>
			fetch('/api/v1/instance').then(
				() => 'answered',
				() => 'failed'
			)
		);
		expect(outcome).toBe('failed');
	} finally {
		await context.setOffline(false);
	}
});

// A new version cannot be produced by a test, so a waiting worker is simulated; the real
// detection logic is covered by src/lib/pwa/update.test.ts.
test('the update notice appears, is accessible, and asks the worker to take over', async ({
	page
}) => {
	await page.addInitScript(() => {
		const posted: unknown[] = [];
		(window as unknown as { posted: unknown[] }).posted = posted;
		const waiting = {
			state: 'installed',
			postMessage: (message: unknown) => posted.push(message),
			addEventListener: () => undefined
		};
		const registration = {
			waiting,
			installing: null,
			addEventListener: () => undefined,
			update: async () => undefined
		};
		navigator.serviceWorker.getRegistration = async () =>
			registration as unknown as ServiceWorkerRegistration;
		Object.defineProperty(navigator.serviceWorker, 'controller', { get: () => ({}) });
	});
	await page.goto('/login');
	const notice = page.getByRole('status').filter({ hasText: 'Neue Version verfügbar' });
	await expect(notice).toBeVisible();
	await checkPage(page);
	await notice.getByRole('button', { name: 'Neu laden' }).click();
	expect(await page.evaluate(() => (window as unknown as { posted: unknown[] }).posted)).toEqual([
		{ type: 'SKIP_WAITING' }
	]);
});

test('the update notice in English', { tag: '@one-size' }, async ({ page }) => {
	await page.addInitScript(() => {
		localStorage.setItem('PARAGLIDE_LOCALE', 'en');
		const registration = {
			waiting: {
				state: 'installed',
				postMessage: () => undefined,
				addEventListener: () => undefined
			},
			installing: null,
			addEventListener: () => undefined,
			update: async () => undefined
		};
		navigator.serviceWorker.getRegistration = async () =>
			registration as unknown as ServiceWorkerRegistration;
		Object.defineProperty(navigator.serviceWorker, 'controller', { get: () => ({}) });
	});
	await page.goto('/login');
	const notice = page.getByRole('status').filter({ hasText: 'New version available' });
	await expect(notice).toBeVisible();
	await expect(notice.getByRole('button', { name: 'Reload' })).toBeVisible();
});
