import type { BrowserContext, Page } from '@playwright/test';
import { swipe } from './finger.ts';
import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import { newPassword, newUsername } from './flow.ts';
import { expectHome, expectVehicle, freshInstance, openMore, signOut } from './totp-flow.ts';

// The app has to start without a connection, too.
test.use({ serviceWorkers: 'allow' });

/**
 * Logging fuel stops without a connection. What every answer of the server does to a waiting stop, two tabs, other accounts
 * and a full disk are tested in src/lib/offline/*.test.ts; here is what only a browser shows. The tests use one database
 * and one session: the second logs its stops after those of the first, the last one ends it.
 */

let session: Awaited<ReturnType<BrowserContext['cookies']>> = [];
let kombi = '';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const save = (page: Page) => page.locator('.footer button[type=submit]');
const message = (page: Page) => page.locator('.messages');
/** A stop in the history: a card on the phone, a row of the table on the desktop. */
const stopRow = (page: Page, text: string | RegExp) =>
	(isDesktop(page) ? page.locator('tr.stop') : page.getByRole('link')).filter({ hasText: text });
const lastStop = (page: Page) => page.getByRole('link').filter({ hasText: 'Letzter Tankstopp' });
const go = (page: Page, name: string) =>
	page.getByRole('navigation').getByRole('link', { name, exact: true }).click();

async function call(page: Page, method: string, path: string, body?: unknown) {
	return page.evaluate(
		async ([verb, url, json]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: verb as string,
				...(json === undefined
					? {}
					: { headers: { 'content-type': 'application/json' }, body: JSON.stringify(json) })
			});
			const text = await response.text();
			return { status: response.status, json: text ? JSON.parse(text) : null };
		},
		[method, path, body] as const
	);
}
const stops = async (page: Page) =>
	(await call(page, 'GET', `/vehicles/${kombi}/fuel-stops`)).json.stops;

const stop = (days: number, km: string) => ({
	occurred_at: new Date(Date.now() - days * 86_400_000).toISOString(),
	odometer_km: km,
	volume_l: '40',
	price_entry: 'total',
	pump_total: '72.00'
});

/** Opens the app and waits until it could do without the server: the shell and the copies are on the device. */
async function readyForOffline(page: Page): Promise<void> {
	await page.goto('/');
	await expectHome(page);
	// A page that opens in the very moment the worker takes over can miss it: then the next opening has it, as for a person.
	const controlled = await page.evaluate(async () => {
		await navigator.serviceWorker.ready;
		return navigator.serviceWorker.controller !== null;
	});
	if (!controlled) {
		await page.reload();
		await expectHome(page);
	}
	await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
	await expect
		.poll(() =>
			page.evaluate(
				(key) =>
					new Promise<boolean>((done) => {
						const open = indexedDB.open('gefuel');
						open.onsuccess = () => {
							const ask = open.result.transaction('cache').objectStore('cache').getKey(key);
							ask.onsuccess = () => {
								open.result.close();
								done(ask.result === key);
							};
						};
					}),
				`stations:${kombi}`
			)
		)
		.toBe(true);
}

async function log(page: Page, litres: string, price: string, km: string): Promise<void> {
	await go(page, 'Tankstopp erfassen');
	await field(page, 'Liter').fill(litres);
	await field(page, 'Bezahlter Preis').fill(price);
	await field(page, 'Kilometerstand').fill(km);
	await save(page).click();
	await expectHome(page);
	await expect(message(page).getByText(/^Auf diesem Gerät gespeichert: /)).toBeVisible();
}

/** Goes on with the session of the first test. */
async function useFirstSession(page: Page, context: BrowserContext): Promise<void> {
	if (session.length === 0) {
		// A failed test starts a new worker, which knows nothing of the first test: only then sign in again.
		await page.goto('/login');
		const login = { username: newUsername, password: newPassword };
		expect((await call(page, 'POST', '/auth/login', login)).status).toBe(200);
		kombi = (await call(page, 'GET', '/vehicles')).json[0].id;
	} else {
		await context.addCookies(session);
	}
}

test('logged without a connection, it is synced exactly once', async ({ page, context, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
	await freshInstance(page);
	const vehicle = { name: 'Kombi', fuel_type: 'petrol', currency: 'CHF' };
	kombi = (await call(page, 'POST', '/vehicles', vehicle)).json.id;
	const first = await call(page, 'POST', `/vehicles/${kombi}/fuel-stops`, stop(9, '1000'));
	expect(first.status).toBe(201);
	session = await context.cookies();
	await readyForOffline(page);

	const arrived: string[] = [];
	page.on('response', (response) => {
		if (response.request().method() === 'POST') arrived.push(new URL(response.url()).pathname);
	});
	await context.setOffline(true);
	// The app starts without the server, knows the vehicle and the last reading, and saves.
	await page.reload();
	await expectVehicle(page, 'Kombi');
	await expect(lastStop(page)).toContainText(/72[.,]00/);
	await go(page, 'Tankstopp erfassen');
	await expect(page.getByText(/^Zuletzt: 1\D?000 km$/)).toBeVisible();
	await page.goBack();
	await expectHome(page);
	await log(page, '35', '63.00', '1500');
	const card = page.getByRole('region', { name: '1 Tankstopp noch nicht synchronisiert' });
	await expect(card).toBeVisible();
	// One notice for both: the stop waits, and the numbers are old.
	await expect(card).toContainText('Die Zahlen hier sind vom letzten Mal');
	await expect(button(page, 'Erneut versuchen')).toHaveCount(0);
	await checkPage(page);

	// In the history and on its page, with a provisional consumption; also after the app was closed.
	await go(page, 'Verlauf');
	const row = stopRow(page, 'Noch nicht synchronisiert');
	await expect(row).toContainText(/63[.,]00/);
	await row.click();
	await expect(page.getByText('Vorläufig, auf diesem Gerät berechnet')).toBeVisible();
	await expect(page.getByText(/^7[.,]0 L\/100 km$/)).toBeVisible();
	await checkPage(page);
	await page.reload();
	await expect(page.getByText(/^7[.,]0 L\/100 km$/)).toBeVisible();

	// Signing out warns.
	await page.goto('/');
	await openMore(page);
	await button(page, 'Abmelden').click();
	const warning = page.getByRole('dialog', { name: '1 Tankstopp ist noch nicht synchronisiert' });
	await expect(warning).toBeVisible();
	await checkPage(page);
	await button(page, 'Angemeldet bleiben').click();
	await expect(warning).toBeHidden();
	await go(page, 'Übersicht');
	await expect(card).toBeVisible();

	// Back online it goes by itself, or on a tap: the browser under test may not say that it is online again.
	await context.setOffline(false);
	await button(page, 'Jetzt synchronisieren')
		.click({ timeout: 3000 })
		.catch(() => undefined);
	await expect(card).toHaveCount(0);
	await expect(lastStop(page)).toContainText(/63[.,]00/);
	const [newest, ...others] = await stops(page);
	expect(newest).toMatchObject({ volume_l: '35', odometer_km: '1500' });
	expect(others).toHaveLength(1);
	expect(arrived.filter((path) => path.endsWith('/fuel-stops'))).toHaveLength(1);
	await page.reload();
	await expectHome(page);
	expect(await stops(page)).toHaveLength(2);
});

test('refused by the server, it stays with the reason until it is corrected', async ({
	page,
	context,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
	await useFirstSession(page, context);
	await readyForOffline(page);
	const before = (await stops(page)).length;
	await context.setOffline(true);
	// Below every stop there is: the form counts in minutes, and stops of the same minute never contradict each other.
	await log(page, '30', '54.00', '900');
	await context.setOffline(false);
	await button(page, 'Jetzt synchronisieren')
		.click({ timeout: 3000 })
		.catch(() => undefined);

	const refused = page.getByRole('link').filter({ hasText: /Muss mindestens 1\D?[05]00 km sein/ });
	await expect(refused).toContainText('Kombi');
	expect(await stops(page)).toHaveLength(before);
	await checkPage(page);
	await go(page, 'Verlauf');
	await expect(stopRow(page, 'Bitte prüfen')).toBeVisible();
	await checkPage(page);
	// Swiped in the list it is discarded after the same question as on its page.
	if (!isDesktop(page)) {
		await swipe(stopRow(page, 'Bitte prüfen'), -120);
		await button(page, 'Löschen').click();
		await expect(page.getByRole('dialog', { name: 'Tankstopp verwerfen?' })).toBeVisible();
		await button(page, 'Behalten').click();
		await expect(stopRow(page, 'Bitte prüfen')).toBeVisible();
	}
	await go(page, 'Übersicht');
	await refused.click();
	await expect(page.getByRole('alert').filter({ hasText: /Muss mindestens/ })).toContainText(
		/Muss mindestens 1\D?[05]00 km sein/
	);
	await checkPage(page);

	// Discarding asks first.
	await button(page, 'Verwerfen').click();
	await expect(page.getByRole('dialog', { name: 'Tankstopp verwerfen?' })).toBeVisible();
	await checkPage(page);
	await button(page, 'Behalten').click();

	await button(page, 'Korrigieren').click();
	await expect(field(page, 'Kilometerstand')).toHaveValue('900');
	await expect(page.getByText(/^Muss mindestens 1\D?[05]00 km sein/)).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('30');
	await checkPage(page);
	await field(page, 'Kilometerstand').fill('1900');
	await save(page).click();
	// On the desktop it was opened beside the table, which shows it now.
	if (isDesktop(page)) {
		await expect(page.getByRole('dialog')).toHaveCount(0);
		await expect(stopRow(page, /1\D900/)).toHaveCount(1);
	} else await expectHome(page);
	await expect(message(page).getByText(/^Gespeichert: 54[.,]00 CHF\. 7[.,]5 L/)).toBeVisible();
	await page.goto('/');
	await expectHome(page);
	await expect(refused).toHaveCount(0);
	const all = await stops(page);
	expect(all).toHaveLength(before + 1);
	expect(all[0]).toMatchObject({ volume_l: '30', odometer_km: '1900' });
});

// The requests of a page that a service worker controls do not pass through the test, so nothing could hold them there.
test.describe('weak reception', () => {
	test.use({ serviceWorkers: 'block' });

	test('a page opens at once while the server does not answer, and hears later what has changed', async ({
		page,
		context,
		guard
	}) => {
		guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
		await useFirstSession(page, context);
		await page.goto('/');
		await expectHome(page);
		await expectVehicle(page, 'Kombi');
		const heading = (name: string) => page.getByRole('heading', { level: 1, name, exact: true });
		const accounts: string[] = [];
		page.on('request', (request) => {
			if (new URL(request.url()).pathname === '/api/v1/me') accounts.push(page.url());
		});

		// Weak reception: every request is on its way, and none comes back.
		const held: string[] = [];
		await context.route('**/api/v1/**', (route) => void held.push(route.request().url()));
		// Far below the 10 seconds after which the app gives up.
		const soon = { timeout: 3000 };
		await go(page, 'Verlauf');
		await expect(heading('Verlauf')).toBeVisible(soon);
		await go(page, 'Kosten');
		await expect(heading('Kosten')).toBeVisible(soon);
		await go(page, 'Mehr');
		await expect(page).toHaveURL(/\/more$/, soon);
		await page.goBack();
		await expect(heading('Kosten')).toBeVisible(soon);
		// One question at a time is enough.
		await expect.poll(() => held.filter((url) => url.endsWith('/api/v1/me')).length).toBe(1);
		expect(accounts).toHaveLength(1);

		// The reception is back, and the vehicle has another name by now: the next page says so.
		await context.unrouteAll({ behavior: 'ignoreErrors' });
		await page.reload();
		const vehicle = (await call(page, 'GET', `/vehicles`)).json[0];
		const renamed = await call(page, 'PUT', `/vehicles/${kombi}`, {
			version: vehicle.version,
			name: 'Kombi neu',
			vehicle_kind: vehicle.vehicle_kind,
			fuel_type: vehicle.fuel_type,
			currency: vehicle.currency
		});
		expect(renamed.status).toBe(200);
		await go(page, 'Übersicht');
		await expectVehicle(page, 'Kombi neu');

		// A vehicle that was just deleted is not in the list, although the server has not said so yet.
		const extra = { name: 'Moped', fuel_type: 'petrol', currency: 'CHF' };
		const moped = (await call(page, 'POST', '/vehicles', extra)).json.id;
		await page.goto('/vehicles');
		await page.getByRole('link', { name: /^Moped/ }).click();
		await expect(page).toHaveURL(new RegExp(`/vehicles/${moped}$`));
		await button(page, 'Fahrzeug löschen').click();
		await expect(page.getByRole('dialog', { name: '„Moped“ löschen?' })).toBeVisible();
		await context.route('**/api/v1/**', (route) =>
			route.request().method() === 'GET' ? undefined : route.fallback()
		);
		await page
			.getByRole('dialog')
			.getByRole('button', { name: 'Fahrzeug löschen', exact: true })
			.click();
		await expect(page).toHaveURL(/\/vehicles$/, soon);
		await expect(page.getByRole('link', { name: /^Kombi neu/ })).toBeVisible(soon);
		await expect(page.getByRole('link', { name: /^Moped/ })).toHaveCount(0);
		await context.unrouteAll({ behavior: 'ignoreErrors' });

		// A new one is there as soon as the list opens again, not only once the server has been asked behind it.
		await page.goto('/vehicles');
		await page.getByRole('main').getByRole('link', { name: 'Fahrzeug hinzufügen' }).click();
		await field(page, 'Name').fill('Roller');
		await field(page, 'Treibstoff').selectOption({ label: 'Benzin' });
		await context.route('**/api/v1/vehicles', async (route) => {
			if (route.request().method() === 'GET') await new Promise((done) => setTimeout(done, 1500));
			await route.fallback();
		});
		await button(page, 'Fahrzeug hinzufügen').click();
		await expect(page).toHaveURL(/\/vehicles$/);
		await expect(page.getByText('„Roller“ ist angelegt.')).toBeVisible();
		expect(
			await page
				.getByRole('main')
				.getByRole('link', { name: /^Roller/ })
				.count()
		).toBe(1);
		await context.unrouteAll({ behavior: 'ignoreErrors' });

		// The pages for signing in are not for somebody who is in, also without a new start of the app.
		const inApp = (path: string) =>
			page.evaluate((href) => {
				const link = document.body.appendChild(document.createElement('a'));
				link.href = href;
				link.click();
				link.remove();
			}, path);
		await inApp('/login');
		await expectHome(page);
		// The session is over, and the app hears of it with the next page.
		await context.clearCookies();
		await go(page, 'Verlauf');
		await expect(heading('Anmelden')).toBeVisible();
	});
});

test('signed out without a connection, nobody is signed in again, and the server ends the session', async ({
	page,
	context,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
	await useFirstSession(page, context);
	await readyForOffline(page);
	await context.setOffline(true);
	await signOut(page);
	const login = page.getByRole('heading', { level: 1, name: 'Anmelden', exact: true });
	await expect(login).toBeVisible();
	// The app was closed, and there still is no connection: it does not open with the copies.
	await page.goto('/');
	await expect(page.getByRole('alert')).toBeVisible();
	await expect(page.getByRole('navigation')).toHaveCount(0);

	// The browser still has the cookie, which no script can remove: the server hears of the sign-out before anything else.
	expect((await context.cookies()).some(({ name }) => name.endsWith('session'))).toBe(true);
	await context.setOffline(false);
	await page.goto('/');
	await expect(login).toBeVisible();
	// Ended there, too, not only forgotten here.
	await context.addCookies(session);
	expect((await call(page, 'GET', '/me')).status).toBe(401);

	// Signed out in another window without a connection: this one is out with its next page.
	const again = { username: newUsername, password: newPassword };
	expect((await call(page, 'POST', '/auth/login', again)).status).toBe(200);
	await page.goto('/');
	await expectHome(page);
	const user = (await call(page, 'GET', '/me')).json.id;
	await page.evaluate(
		(id) => localStorage.setItem('gefuel.sign-out-owed', JSON.stringify({ user: id })),
		user
	);
	await go(page, 'Verlauf');
	await expect(login).toBeVisible();
	expect((await call(page, 'GET', '/me')).status).toBe(401);
});
