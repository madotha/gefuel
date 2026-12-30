import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, newDevice, test } from './fixtures.ts';
import { usedStrict } from './limits.ts';
import { ask, freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/**
 * Push messages. No browser under test gets a real one: the browser's side (permission, subscription) is a stand-in here, the server's side is
 * real up to the request to the push service, which has its own tests in the backend. What a real phone shows is checked by hand before
 * a release (concept/operations.md). The tests run in this order on one fresh database.
 */

const push = (page: Page) => page.locator('#push');
const here = (page: Page) => push(page).getByRole('switch', { name: 'Auf diesem Gerät' });

/** The browser's side, kept over a reload like a real subscription. With a real key: the server checks it. */
async function standIn(page: Page): Promise<void> {
	await page.addInitScript(() => {
		const KEY = 'stand-in-subscription';
		const text = (bytes: ArrayBuffer) =>
			btoa(String.fromCharCode(...new Uint8Array(bytes)))
				.replaceAll('+', '-')
				.replaceAll('/', '_')
				.replaceAll('=', '');
		const kept = () => {
			const found = JSON.parse(localStorage.getItem(KEY) ?? 'null');
			if (!found) return null;
			return {
				endpoint: found.endpoint,
				options: { applicationServerKey: Uint8Array.from(found.key as number[]).buffer },
				toJSON: () => ({ endpoint: found.endpoint, keys: found.keys }),
				unsubscribe: async () => {
					localStorage.removeItem(KEY);
					return true;
				}
			};
		};
		const pushManager = {
			getSubscription: async () => kept(),
			subscribe: async (options: { applicationServerKey: Uint8Array }) => {
				const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, [
					'deriveBits'
				]);
				const found = {
					endpoint: `https://updates.push.services.mozilla.com/wpush/v2/${crypto.randomUUID()}`,
					key: [...options.applicationServerKey],
					keys: {
						p256dh: text(await crypto.subtle.exportKey('raw', pair.publicKey)),
						auth: text(crypto.getRandomValues(new Uint8Array(16)).buffer)
					}
				};
				localStorage.setItem(KEY, JSON.stringify(found));
				return kept();
			}
		};
		const registration = Object.assign(new EventTarget(), {
			pushManager,
			installing: null,
			waiting: null,
			active: null,
			update: async () => undefined
		});
		const container = navigator.serviceWorker;
		Object.defineProperty(container, 'ready', { get: async () => registration });
		Object.defineProperty(container, 'getRegistration', { value: async () => registration });
		const PERMISSION = 'stand-in-permission';
		Object.defineProperty(window, 'PushManager', { value: class {}, configurable: true });
		Object.defineProperty(window, 'Notification', {
			configurable: true,
			value: {
				get permission() {
					return localStorage.getItem(PERMISSION) ?? 'default';
				},
				requestPermission: async () => {
					localStorage.setItem(PERMISSION, 'granted');
					return 'granted';
				}
			}
		});
		// The installed app: without it an iPhone cannot.
		Object.defineProperty(navigator, 'standalone', { value: true });
	});
}

/** The settings of reminders: on the desktop they stand under the vehicles. */
async function openSettings(page: Page): Promise<void> {
	await page.goto(isDesktop(page) ? '/vehicles' : '/settings');
	await expect(push(page).getByRole('switch', { name: 'Einzelheiten anzeigen' })).toBeEnabled();
}

test('a device is switched on, tested, and off again after signing out', async ({
	page,
	browser
}) => {
	test.setTimeout(150_000);
	await freshInstance(page);
	if (!isDesktop(page)) {
		// The iPhone's browser itself: the way leads to the installation.
		await openSettings(page);
		await expect(push(page).getByRole('link', { name: 'Zuerst installieren' })).toBeVisible();
		await expect(here(page)).toHaveCount(0);
	}

	const context = await newDevice(browser);
	const app = await context.newPage();
	await standIn(app);
	await signedIn(app, newUsername, newPassword);
	await openSettings(app);
	await expect(here(app)).not.toBeChecked();
	await here(app).click();
	await expect(here(app)).toBeChecked();
	await expect(here(app)).toBeEnabled();
	// It is a device of this account, and the app starts with it.
	await openSettings(app);
	await expect(here(app)).toBeChecked();

	// What the lock screen says.
	const detail = push(app).getByRole('switch', { name: 'Einzelheiten anzeigen' });
	await expect(detail).not.toBeChecked();
	await detail.click();
	await expect(detail).toBeChecked();
	await expect(push(app).getByText('Mit Fahrzeug, Termin und Datum.')).toBeVisible();
	await expect(detail).toBeEnabled();

	// Nothing goes to a real push service.
	await app.route('**/api/v1/me/push/devices/*/test', (route) =>
		route.fulfill({ json: { result: 'sent' } })
	);
	await app.getByRole('button', { name: 'Testnachricht senden' }).click();
	await expect(app.getByText('Gesendet. Die Nachricht sollte gleich erscheinen.')).toBeVisible();
	await expectNoOverflow(app, 'the settings of push messages');
	await checkPage(app);

	// Another device of the same person sees it, and can end it.
	const second = isDesktop(page) ? '/vehicles' : '/settings';
	await page.goto(second);
	const others = page.locator('#push-devices');
	await others.getByRole('button', { name: /^Entfernen/ }).click();
	await expect(others).toHaveCount(0);
	await openSettings(app);
	// Off is also how it looks before the server has answered: only then it can be tapped.
	await expect(here(app)).toBeEnabled();
	await expect(here(app)).not.toBeChecked();
	expect(await app.evaluate(() => localStorage.getItem('stand-in-subscription'))).toBeNull();

	// Signing out ends it on both sides.
	await here(app).click();
	await expect(here(app)).toBeChecked();
	await expect(here(app)).toBeEnabled();
	await app.goto('/more');
	await app.getByRole('button', { name: 'Abmelden' }).click();
	await expect(app.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	expect(await app.evaluate(() => localStorage.getItem('stand-in-subscription'))).toBeNull();
	await page.goto(second);
	await expect(push(page)).toBeVisible();
	await expect(others).toHaveCount(0);
	await context.close();
});

test('a sign-in after the session ran out keeps the messages, also when all others are signed out', async ({
	browser
}) => {
	const context = await newDevice(browser);
	const app = await context.newPage();
	await standIn(app);
	await signedIn(app, newUsername, newPassword);
	await openSettings(app);
	await here(app).click();
	await expect(here(app)).toBeChecked();
	await expect(here(app)).toBeEnabled();
	// Loaded with the messages on: the app has made its check for this person.
	await openSettings(app);
	await expect(here(app)).toBeChecked();

	// The open app hears that it is signed out, and the person signs in without loading it again.
	await context.clearCookies();
	await push(app).getByRole('switch', { name: 'Einzelheiten anzeigen' }).click();
	await expect(app.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	usedStrict(1);
	await app.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await app.getByLabel('Passwort', { exact: true }).fill(newPassword);
	const [linked] = await Promise.all([
		app.waitForResponse(
			(answer) =>
				new URL(answer.url()).pathname === '/api/v1/me/push/devices' &&
				answer.request().method() === 'POST'
		),
		app.getByRole('button', { name: 'Anmelden', exact: true }).click()
	]);
	expect(linked.status()).toBe(200);

	await ask(context, '/me/sessions', undefined, 'DELETE');
	await openSettings(app);
	await expect(here(app)).toBeChecked();
	await context.close();
});

test.describe('the service worker', () => {
	test.use({ serviceWorkers: 'allow' });

	test('shows a message, and a tap leads the open app to the inbox', async ({
		page,
		context,
		browserName
	}) => {
		test.skip(browserName !== 'chromium', 'Only Chromium lets a test into the service worker');
		await signedIn(page, newUsername, newPassword);
		await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
		const worker = context.serviceWorkers()[0]!;
		// A browser without a screen shows no notifications: the worker is asked what it would show. The events are made here, as the
		// browser would send them.
		const shown = await worker.evaluate(
			async (messages) => {
				const { registration } = globalThis as unknown as {
					registration: ServiceWorkerRegistration;
				};
				const seen: [string, NotificationOptions][] = [];
				registration.showNotification = async (title, options = {}) => {
					seen.push([title, options]);
				};
				const send = async (kind: string, facts: object) => {
					const work: Promise<unknown>[] = [];
					const waitUntil = (one: Promise<unknown>) => void work.push(one);
					globalThis.dispatchEvent(Object.assign(new Event(kind), { ...facts, waitUntil }));
					await Promise.all(work);
				};
				for (const text of messages) await send('push', { data: { json: () => JSON.parse(text) } });
				// A tap on the last one.
				const { data } = seen.at(-1)![1];
				await send('notificationclick', { notification: { data, close: () => undefined } });
				return seen.map(([title, { body = '', data: path }]) => [title, body, path]);
			},
			['https://example.org/elsewhere', `${new URL(page.url()).origin}/inbox`]
				.map((navigate) =>
					JSON.stringify({
						web_push: 8030,
						notification: { title: 'Gefuel', body: 'Ein Termin steht an.', tag: 'due-1', navigate }
					})
				)
				.toSpliced(0, 0, 'not ours')
		);
		expect(shown).toEqual([
			['Gefuel', '', '/'],
			['Gefuel', 'Ein Termin steht an.', '/'],
			['Gefuel', 'Ein Termin steht an.', '/inbox']
		]);
		await expect(page).toHaveURL(/\/inbox$/);
	});
});
