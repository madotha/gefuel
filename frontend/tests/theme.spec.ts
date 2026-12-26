import type { Page } from '@playwright/test';
import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import {
	addForm,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	openMore,
	signIn,
	signOut,
	skipVehicle
} from './totp-flow.ts';

/**
 * The theme switch in "Mehr": system, light or dark, against both settings of the system. The tests run in this order
 * on one fresh database (./dev e2e recreates it before this file runs): the first signs up, the others sign in.
 */

type Mode = 'system' | 'light' | 'dark';
type Theme = 'light' | 'dark';

const LABEL: Record<Mode, string> = { system: 'System', light: 'Hell', dark: 'Dunkel' };
const BACKGROUND: Record<Theme, string> = { light: 'rgb(220, 232, 235)', dark: 'rgb(9, 32, 31)' };
const BARS: Record<Theme, string> = { light: '#dce8eb', dark: '#09201f' };
const MODES: Mode[] = ['system', 'light', 'dark'];
const SYSTEMS: Theme[] = ['light', 'dark'];

const resolved = (mode: Mode, system: Theme): Theme => (mode === 'system' ? system : mode);
const radio = (page: Page, mode: Mode) =>
	page.getByRole('radio', { name: LABEL[mode], exact: true });

/** Everything the theme touches on the page now. */
const look = (page: Page) =>
	page.evaluate(() => ({
		theme: document.documentElement.dataset.theme,
		scheme: getComputedStyle(document.documentElement).colorScheme,
		background: getComputedStyle(document.documentElement).backgroundColor,
		bars: document.querySelector('meta[name="theme-color"]')?.getAttribute('content'),
		stored: localStorage.getItem('gefuel-theme')
	}));

async function expectTheme(page: Page, theme: Theme): Promise<void> {
	expect(await look(page)).toMatchObject({
		theme,
		scheme: theme,
		background: BACKGROUND[theme],
		bars: BARS[theme]
	});
}

/** The system changes its setting; returns when the page has been told and has had its turn. */
async function switchSystem(page: Page, scheme: Theme): Promise<void> {
	await page.evaluate(() => {
		const w = window as unknown as { told?: boolean };
		w.told = false;
		matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => (w.told = true), {
			once: true
		});
	});
	await page.emulateMedia({ colorScheme: scheme });
	await expect
		.poll(() => page.evaluate(() => (window as unknown as { told?: boolean }).told))
		.toBe(true);
	// The app's own listener was added first, so it has run; one more turn for the repaint.
	await page.evaluate(() => new Promise((done) => setTimeout(done, 50)));
}

/** Calls the API as the signed-in user, as another device of theirs would. */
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
const accountMode = async (page: Page) => (await call(page, 'GET', '/me')).json.color_mode;

async function signUp(page: Page): Promise<void> {
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
}

test('all three choices, against both settings of the system: at once, kept, in the account', async ({
	page
}) => {
	test.setTimeout(180_000);
	await signUp(page);
	await openMore(page);
	await expect(page.getByRole('group', { name: 'Darstellung', exact: true })).toBeVisible();
	await expect(radio(page, 'system')).toBeChecked();
	expect(await accountMode(page)).toBe('system');
	await checkPage(page);

	// Not "system" first: choosing what is chosen already changes nothing.
	await radio(page, 'dark').check();
	for (const system of SYSTEMS) {
		await page.emulateMedia({ colorScheme: system });
		for (const mode of MODES) {
			// The page is not reloaded: this marker survives only a page that stays.
			await page.evaluate(() => ((window as unknown as { stays: boolean }).stays = true));
			await radio(page, mode).check();
			await expectTheme(page, resolved(mode, system));
			expect((await look(page)).stored).toBe(mode);
			expect(await page.evaluate(() => (window as unknown as { stays?: boolean }).stays)).toBe(
				true
			);
			await expect.poll(() => accountMode(page)).toBe(mode);

			// Kept after a reload, with no flash: the attribute is there before the app starts.
			await page.reload();
			await expect(radio(page, mode)).toBeChecked();
			await expectTheme(page, resolved(mode, system));
		}
	}

	// "System" follows the system while the page is open; light and dark do not.
	await radio(page, 'system').check();
	await switchSystem(page, 'light');
	await expectTheme(page, 'light');
	await switchSystem(page, 'dark');
	await expectTheme(page, 'dark');
	await radio(page, 'light').check();
	await switchSystem(page, 'light');
	await switchSystem(page, 'dark');
	await expectTheme(page, 'light');
});

test('the account wins once it is loaded; the login page shows the device; a new sign-in keeps it', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/me$/);
	await page.emulateMedia({ colorScheme: 'light' });
	await signIn(page, newUsername, newPassword);
	await expectTheme(page, 'light');

	// Chosen on another device: it arrives here with the next load, whatever this device kept.
	expect((await call(page, 'PATCH', '/me', { color_mode: 'dark' })).status).toBe(200);
	await page.evaluate(() => localStorage.setItem('gefuel-theme', 'light'));
	await page.reload();
	// First the device's choice, as the script sets it; the account's replaces it as soon as it is loaded.
	await expect.poll(async () => (await look(page)).theme).toBe('dark');
	await expectTheme(page, 'dark');
	expect((await look(page)).stored).toBe('dark');
	await openMore(page);
	await expect(radio(page, 'dark')).toBeChecked();

	// Signed out: the page shows what the device kept, and not a word of the account.
	await signOut(page);
	await expectTheme(page, 'dark');
	await checkPage(page);
	await page.reload();
	await expectTheme(page, 'dark');
	expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(newUsername);

	// A new sign-in shows the account's choice again.
	await signIn(page, newUsername, newPassword);
	await expectTheme(page, 'dark');
	await openMore(page);
	await expect(radio(page, 'dark')).toBeChecked();
	await radio(page, 'system').check();
	await expect.poll(() => accountMode(page)).toBe('system');
	await signOut(page);
	await expectTheme(page, 'light');
});

test('no wrong first paint, also without a connection', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\//);
	// Records every value of the attribute from the first moment, and what the first paint shows.
	await page.addInitScript(() => {
		const seen: string[] = [];
		const paints: string[] = [];
		(window as unknown as { seen: string[]; paints: string[] }).seen = seen;
		(window as unknown as { seen: string[]; paints: string[] }).paints = paints;
		// <html> does not exist yet when this runs: watch from the document.
		new MutationObserver(() => seen.push(document.documentElement.dataset.theme ?? '')).observe(
			document,
			{ attributes: true, subtree: true, attributeFilter: ['data-theme'] }
		);
		new PerformanceObserver(() =>
			paints.push(getComputedStyle(document.documentElement).backgroundColor)
		).observe({ type: 'paint', buffered: true });
	});
	for (const system of SYSTEMS) {
		await page.emulateMedia({ colorScheme: system });
		for (const mode of MODES) {
			await page.goto('/login');
			await page.evaluate((value) => localStorage.setItem('gefuel-theme', value), mode);
			// The app cannot be reached: the device's choice alone decides.
			await page.route('**/api/**', (route) => route.abort());
			await page.reload();
			const theme = resolved(mode, system);
			const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen);
			// The attribute is set once (by the script before the first paint) and never changes.
			expect(seen, `${mode} on a ${system} system`).toEqual([theme]);
			// A paint can be reported a moment after the load.
			await expect
				.poll(() => page.evaluate(() => (window as unknown as { paints: string[] }).paints.length))
				.toBeGreaterThan(0);
			const shown = await page.evaluate(() => (window as unknown as { paints: string[] }).paints);
			for (const background of shown) expect(background).toBe(BACKGROUND[theme]);
			await expectTheme(page, theme);
			await page.unroute('**/api/**');
		}
	}
});

test('a failed save keeps the theme on this device, says so, and is saved again later', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/me$/);
	await page.emulateMedia({ colorScheme: 'light' });
	await signIn(page, newUsername, newPassword);
	await openMore(page);
	await radio(page, 'system').check();
	await expect.poll(() => accountMode(page)).toBe('system');

	await page.route('**/api/v1/me', (route) =>
		route.request().method() === 'PATCH' ? route.abort() : route.continue()
	);
	await radio(page, 'dark').check();
	await expectTheme(page, 'dark');
	const message = page.getByText(
		'Die Darstellung gilt nur auf diesem Gerät: Im Konto konnte sie nicht gespeichert werden.'
	);
	await expect(message).toBeVisible();
	await checkPage(page);
	await expect(radio(page, 'dark')).toBeChecked();
	await page.unroute('**/api/v1/me');
	expect(await accountMode(page)).toBe('system');

	// The next load saves what could not be saved, instead of taking the old value from the account.
	await page.reload();
	await expectTheme(page, 'dark');
	await expect.poll(() => accountMode(page)).toBe('dark');
	await openMore(page);
	await expect(radio(page, 'dark')).toBeChecked();

	// The same with a server error.
	await page.route('**/api/v1/me', (route) =>
		route.request().method() === 'PATCH' ? route.fulfill({ status: 500 }) : route.continue()
	);
	await radio(page, 'light').check();
	await expectTheme(page, 'light');
	await expect(message).toBeVisible();
	await page.unroute('**/api/v1/me');
	await radio(page, 'system').check();
	await expect.poll(() => accountMode(page)).toBe('system');
});

test('the keyboard works: arrows choose, and it applies at once', async ({ page }) => {
	await page.emulateMedia({ colorScheme: 'light' });
	await signIn(page, newUsername, newPassword);
	await openMore(page);
	await radio(page, 'system').check();
	await radio(page, 'system').focus();
	await page.keyboard.press('ArrowRight');
	await expect(radio(page, 'light')).toBeChecked();
	await expectTheme(page, 'light');
	await page.keyboard.press('ArrowRight');
	await expect(radio(page, 'dark')).toBeChecked();
	await expectTheme(page, 'dark');
	await expect.poll(() => accountMode(page)).toBe('dark');
	await expect(radio(page, 'dark')).toBeFocused();
	await page.keyboard.press('ArrowLeft');
	await page.keyboard.press('ArrowLeft');
	await expect(radio(page, 'system')).toBeChecked();
	await expectTheme(page, 'light');
	await expect.poll(() => accountMode(page)).toBe('system');
	// The focus can be seen in the chosen theme.
	await radio(page, 'dark').focus();
	await page.keyboard.press('Space');
	await checkPage(page);
});

test('every page follows the choice, light on a dark system and dark on a light one (axe)', async ({
	page
}) => {
	test.setTimeout(180_000);
	await signIn(page, newUsername, newPassword);
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Kombi',
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	expect(made.status).toBe(201);
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: made.json.id })).status).toBe(200);
	for (const [day, km] of [
		['2026-11-01', 10_000],
		['2026-11-20', 10_500]
	] as const) {
		const stop = await call(page, 'POST', `/vehicles/${made.json.id}/fuel-stops`, {
			occurred_at: `${day}T12:00:00+01:00`,
			odometer_km: String(km),
			volume_l: '35',
			price_entry: 'total',
			pump_total: '60.00'
		});
		expect(stop.status, JSON.stringify(stop.json)).toBe(201);
	}

	for (const [system, mode] of [
		['dark', 'light'],
		['light', 'dark']
	] as const) {
		await page.emulateMedia({ colorScheme: system });
		await page.goto('/more');
		await radio(page, mode).check();
		await expect.poll(() => accountMode(page)).toBe(mode);
		for (const path of ['/', '/add', '/history', '/costs', '/settings', '/more']) {
			await page.goto(path);
			await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
			if (path === '/add') await expect(addForm(page)).toBeVisible();
			await expectTheme(page, mode);
			await checkPage(page);
		}
		// The sheet with the vehicles; on the desktop, which has none, the one with the form.
		await page.goto('/add');
		const wide = isDesktop(page);
		if (!wide)
			await addForm(page)
				.getByRole('button', { name: /: Fahrzeug wechseln$/ })
				.click();
		const sheet = page.getByRole('dialog', {
			name: wide ? 'Neuer Tankstopp' : 'Fahrzeug wählen',
			exact: true
		});
		await expect(sheet).toBeVisible();
		await checkPage(page);
		await page.keyboard.press('Escape');
		await expect(sheet).toHaveCount(0);
		// The form would still be there after loading the page again.
		if (!wide) await page.keyboard.press('Escape');
		await expect(addForm(page)).toHaveCount(0);
		await page.goto('/');

		// Signed out: the login page, with the device's choice.
		await signOut(page);
		await expectTheme(page, mode);
		await checkPage(page);
		await signIn(page, newUsername, newPassword);
	}
});

test('the texts in English', { tag: '@one-size' }, async ({ page }) => {
	await page.emulateMedia({ colorScheme: 'light' });
	await signIn(page, newUsername, newPassword);
	await openMore(page);
	await page.getByRole('button', { name: 'English', exact: true }).click();
	await expect(page.getByRole('group', { name: 'Appearance', exact: true })).toBeVisible();
	for (const name of ['System', 'Light', 'Dark'])
		await expect(page.getByRole('radio', { name, exact: true })).toBeVisible();
	await page.getByRole('radio', { name: 'Dark', exact: true }).check();
	await expectTheme(page, 'dark');
	await checkPage(page);
	await page.route('**/api/v1/me', (route) =>
		route.request().method() === 'PATCH' ? route.abort() : route.continue()
	);
	await page.getByRole('radio', { name: 'Light', exact: true }).check();
	await expect(
		page.getByText(
			'The appearance applies to this device only: it could not be saved to your account.'
		)
	).toBeVisible();
	await page.unroute('**/api/v1/me');
	await page.getByRole('radio', { name: 'System', exact: true }).check();
	await expect.poll(() => accountMode(page)).toBe('system');
	await page.getByRole('button', { name: 'Deutsch', exact: true }).click();
});
