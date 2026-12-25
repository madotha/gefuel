import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, phoneLayout, test } from './fixtures.ts';
import {
	addForm,
	expectHome,
	expectMore,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	openSettings,
	skipVehicle
} from './totp-flow.ts';

/**
 * The app shell: navigation, vehicle switcher and the dashboard's states without stops. The tests run in this order on
 * one fresh database (./dev e2e recreates it before this file runs): the second signs up, the third signs in again.
 */

const navigation = (page: Page) =>
	page.getByRole('navigation', { name: 'Hauptnavigation', exact: true });
const tab = (page: Page, name: string) => navigation(page).getByRole('link', { name, exact: true });
const pill = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ });
const sheet = (page: Page) => page.getByRole('dialog', { name: 'Fahrzeug wählen', exact: true });
const pageTitle = (page: Page, name: string) => page.getByRole('heading', { level: 1, name });

/** A new vehicle, made by the app's own API as the signed-in user (its page has tests/vehicles.spec.ts). */
async function addVehicle(page: Page, name: string, fuel: string): Promise<void> {
	const status = await page.evaluate(
		async (body) => {
			const response = await fetch('/api/v1/vehicles', {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(body)
			});
			return response.status;
		},
		{ name, fuel_type: fuel }
	);
	expect(status).toBe(201);
}

test('the login page has no navigation', async ({ page }) => {
	await page.goto('/');
	await expect(page).toHaveURL(/\/login$/);
	await expect(pageTitle(page, 'Anmelden')).toBeVisible();
	await expect(page.getByRole('navigation', { name: 'Hauptnavigation' })).toHaveCount(0);
	await expect(pill(page)).toHaveCount(0);
});

test('tabs, "Back", the states without a vehicle and without stops, and the vehicle switcher', async ({
	page
}) => {
	test.setTimeout(180_000);
	// One pixel below the desktop layout everything is as on the phone (the desktop: tests/desktop.spec.ts).
	await phoneLayout(page);
	await firstRunToTotpStep(page);
	await expect(navigation(page)).toHaveCount(0);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);

	// No vehicle: the way to one's own, the hint about shared ones, the add button does nothing.
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	await expect(
		page.getByText('Wartest du auf ein geteiltes Fahrzeug?', { exact: true })
	).toBeVisible();
	const add = tab(page, 'Tankstopp erfassen');
	await expect(add).toHaveAttribute('aria-disabled', 'true');
	await add.click({ force: true });
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('main').getByText('Tankstopp erfassen')).toHaveCount(0);
	await checkPage(page);
	await page.getByRole('link', { name: 'Eigenes Fahrzeug hinzufügen', exact: true }).click();
	await expect(pageTitle(page, 'Neues Fahrzeug')).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: 'Abbrechen', exact: true }).click();
	await expectHome(page);

	// The tabs.
	for (const [name, path] of [
		['Verlauf', '/history'],
		['Statistik', '/stats'],
		['Mehr', '/more'],
		['Übersicht', '/']
	]) {
		await tab(page, name).click();
		await expect(page).toHaveURL((url) => url.pathname === path);
		await expect(pageTitle(page, name)).toBeVisible();
		await expect(tab(page, name)).toHaveAttribute('aria-current', 'page');
		await expect(navigation(page).locator('[aria-current]')).toHaveCount(1);
		await checkPage(page);
	}
	// The names are on screen, not only for screen readers.
	const names = await navigation(page)
		.locator('.label')
		.evaluateAll((labels) => labels.map((label) => label.getBoundingClientRect().width));
	expect(names).toHaveLength(4);
	expect(Math.min(...names)).toBeGreaterThan(10);

	// A page below a tab keeps the navigation; "Back" and the back gesture lead to the tab.
	await openSettings(page);
	await expect(tab(page, 'Mehr')).toHaveAttribute('aria-current', 'true');
	// At the top the bar is clear; over scrolled content it is glass and names the page.
	const bar = page.getByRole('main').locator('header');
	await expect(bar).not.toHaveClass(/glass/);
	await page.evaluate(() => window.scrollTo(0, 300));
	await expect(bar).toHaveClass(/glass/);
	await expect(bar.getByText('Einstellungen', { exact: true })).toBeVisible();
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expectMore(page);
	await page.getByRole('link', { name: 'Verwaltung', exact: true }).click();
	await expect(pageTitle(page, 'Verwaltung')).toBeVisible();
	// Its parts are one level deeper, and "Back" leads up one by one.
	await page.getByRole('link', { name: 'Karte', exact: true }).click();
	await expect(pageTitle(page, 'Karte')).toBeVisible();
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expect(pageTitle(page, 'Verwaltung')).toBeVisible();
	await page.goBack();
	await expectMore(page);
	// Opened directly, "Back" still goes up one level.
	await page.goto('/settings');
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expectMore(page);

	// A vehicle appears by itself when the app comes back to the foreground: no stops yet.
	await tab(page, 'Übersicht').click();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	await addVehicle(page, 'Kombi', 'petrol');
	await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Tankstopp' })).toBeVisible();
	await expect(page.getByText('Erfasse den ersten Tankstopp für Kombi.')).toBeVisible();
	await expect(pill(page)).toHaveAccessibleName('Kombi: Fahrzeug wechseln');
	await expect(add).not.toHaveAttribute('aria-disabled');
	await checkPage(page);

	// The labelled button and the add button open the form over the page, which stays where it is.
	for (const button of [
		page.getByRole('main').getByRole('link', { name: 'Tankstopp erfassen', exact: true }),
		add
	]) {
		await button.click();
		await expect(addForm(page)).toBeVisible();
		await expect(page).toHaveURL(/\/$/);
		await checkPage(page);
		await page.getByRole('button', { name: 'Abbrechen', exact: true }).click();
		await expectHome(page);
	}

	// The vehicle sheet with the keyboard: the focus moves in, stays in, and returns.
	await addVehicle(page, 'Zweitwagen', 'diesel');
	await page.reload();
	await pill(page).focus();
	await page.keyboard.press('Enter');
	await expect(sheet(page)).toBeVisible();
	const inside = () =>
		page.evaluate(() => document.activeElement?.closest('dialog[open]') !== null);
	expect(await inside()).toBe(true);
	for (let i = 0; i < 7; i += 1) {
		await page.keyboard.press('Tab');
		expect(await inside(), `Tab ${i + 1}`).toBe(true);
	}
	for (let i = 0; i < 7; i += 1) {
		await page.keyboard.press('Shift+Tab');
		expect(await inside(), `Shift+Tab ${i + 1}`).toBe(true);
	}
	await checkPage(page);
	// One blurred layer: the bars under the sheet are solid.
	const blur = (selector: string) =>
		page.evaluate((s) => {
			const style = getComputedStyle(document.querySelector(s) as Element);
			return style.backdropFilter || style.getPropertyValue('-webkit-backdrop-filter');
		}, selector);
	expect(await blur('dialog')).toContain('blur(30px)');
	expect(await blur('nav.glass')).toBe('none');
	await page.keyboard.press('Escape');
	await expect(sheet(page)).toBeHidden();
	await expect(pill(page)).toBeFocused();
	expect(await blur('nav.glass')).toContain('blur(30px)');

	// Choosing a vehicle: the sheet closes and the whole app shows the other vehicle, also later.
	await pill(page).click();
	await expect(sheet(page).getByRole('button', { name: /^Kombi/ })).toHaveAttribute(
		'aria-pressed',
		'true'
	);
	await sheet(page)
		.getByRole('button', { name: /^Zweitwagen/ })
		.click();
	await expect(sheet(page)).toBeHidden();
	await expect(pill(page)).toHaveAccessibleName('Zweitwagen: Fahrzeug wechseln');
	await expect(pill(page)).toBeFocused();
	await expect(page.getByText('Erfasse den ersten Tankstopp für Zweitwagen.')).toBeVisible();
	await page.reload();
	await expect(pill(page)).toHaveAccessibleName('Zweitwagen: Fahrzeug wechseln');

	// The back gesture, the close button and a tap beside the sheet close it, on the same page.
	await pill(page).click();
	await expect(sheet(page)).toBeVisible();
	await page.goBack();
	await expect(sheet(page)).toBeHidden();
	await expectHome(page);
	await pill(page).click();
	await sheet(page).getByRole('button', { name: 'Schließen', exact: true }).click();
	await expect(sheet(page)).toBeHidden();
	await pill(page).click();
	await expect(sheet(page)).toBeVisible();
	await page.mouse.click(10, 10);
	await expect(sheet(page)).toBeHidden();
	await expectHome(page);

	// From the sheet to the vehicles, and back to the page it was opened on, without the sheet.
	await pill(page).click();
	await sheet(page).getByRole('link', { name: 'Alle Fahrzeuge verwalten', exact: true }).click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByText('Diesel · dein Fahrzeug · Standard', { exact: true })).toBeVisible();
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expectHome(page);
	await expect(sheet(page)).toBeHidden();
});

test('the tapped tab is marked before its page is there', async ({ page }) => {
	await page.goto('/login');
	await page.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expectHome(page);
	// The page's own files do not arrive yet.
	let arrive = () => {};
	const held = new Promise<void>((resolve) => (arrive = resolve));
	await page.route('**/_app/immutable/**', async (route) => {
		await held;
		await route.continue();
	});
	await tab(page, 'Statistik').click();
	await expect(tab(page, 'Statistik')).toHaveAttribute('aria-current', 'page');
	await expect(navigation(page).locator('[aria-current]')).toHaveCount(1);
	await expect(pageTitle(page, 'Übersicht')).toBeVisible();
	arrive();
	await expect(pageTitle(page, 'Statistik')).toBeVisible();
	await expect(tab(page, 'Statistik')).toHaveAttribute('aria-current', 'page');
	await page.unrouteAll({ behavior: 'wait' });
});

test('small windows, very large text and less transparency', async ({ page, browserName }) => {
	await page.goto('/login');
	await page.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expectHome(page);

	for (const [width, height, text] of [
		[320, 568, '100%'],
		[375, 667, '100%'],
		[390, 844, '200%'],
		[320, 568, '200%']
	] as const) {
		await page.setViewportSize({ width, height });
		for (const path of [
			'/',
			'/history',
			'/more',
			'/vehicles',
			'/vehicles/new',
			'/settings',
			'/admin',
			'/admin/users',
			'/admin/access',
			'/admin/map',
			'/add'
		]) {
			const what = `${path} at ${width}x${height}, text ${text}`;
			await page.goto(path);
			await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
			if (path === '/add') await expect(addForm(page)).toBeVisible();
			await page.evaluate((size) => {
				document.documentElement.style.fontSize = size;
			}, text);
			await expectNoOverflow(page, what);
		}
		// The form would still be there after loading the page again.
		await page.keyboard.press('Escape');
		await expect(addForm(page)).toHaveCount(0);
		await page.goto('/');
		await page.evaluate((size) => {
			document.documentElement.style.fontSize = size;
		}, text);
		await pill(page).click();
		await expect(sheet(page)).toBeVisible();
		await expectNoOverflow(page, `vehicle sheet at ${width}x${height}, text ${text}`);
		await checkPage(page);
	}

	// Playwright can ask for less transparency only through Chromium's own protocol.
	if (browserName === 'chromium') {
		await page.goto('/');
		const session = await page.context().newCDPSession(page);
		await session.send('Emulation.setEmulatedMedia', {
			features: [{ name: 'prefers-reduced-transparency', value: 'reduce' }]
		});
		const style = await page.locator('nav.glass').evaluate((nav) => {
			const { backdropFilter, backgroundColor } = getComputedStyle(nav);
			return { backdropFilter, backgroundColor };
		});
		expect(style).toEqual({ backdropFilter: 'none', backgroundColor: 'rgb(249, 249, 249)' });
	}
});
