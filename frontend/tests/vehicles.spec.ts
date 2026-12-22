import { readFileSync } from 'node:fs';
import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import {
	expectHome,
	expectMore,
	firstRunToTotpStep,
	openFromMore,
	openMore,
	signIn
} from './totp-flow.ts';

/**
 * The vehicle pages. The tests run in this order on one fresh database (./dev e2e recreates it before this file runs):
 * the admin adds a vehicle in the wizard and invites someone, whose vehicles the later tests change. Eight of the ten strict
 * requests per minute.
 *
 * Shared vehicles: there is no way to share one through the app yet, so the last test changes the role in the server's
 * answer. That the server allows each role only what it may is tested in backend/crates/gefuel/tests/vehicles.rs.
 */

const driver = 'mia';
const driverPassword = 'a long sentence for the driver';
let invitation = '';

const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const choice = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });
const chooseFuel = (page: Page, label: string) =>
	choice(page, 'Treibstoff').selectOption({ label });
const otherFuel = (page: Page) =>
	page.getByRole('textbox', { name: 'Welcher Treibstoff? (optional)', exact: true });
/** The icon in front of the chosen vehicle type. */
const typeIcon = (page: Page) =>
	page
		.locator('.box', { has: choice(page, 'Fahrzeugart') })
		.locator('svg path')
		.first();
const pill = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ });
/** A vehicle in the list. */
const row = (page: Page, name: string) =>
	page.getByRole('main').getByRole('link', { name: new RegExp(`^${name} `) });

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

/** Small windows and very large text; the window and the text are as before afterwards. */
async function inSmallWindows(
	page: Page,
	check: (width: number, text: string) => Promise<void>
): Promise<void> {
	const before = page.viewportSize();
	const size = (text: string) =>
		page.evaluate((value) => {
			document.documentElement.style.fontSize = value;
		}, text);
	for (const [width, height, text] of [
		[320, 568, '100%'],
		[375, 667, '200%'],
		[320, 568, '200%']
	] as const) {
		await page.setViewportSize({ width, height });
		await size(text);
		await check(width, text);
	}
	if (before) await page.setViewportSize(before);
	await size('');
}

const checkSmallWindows = (page: Page, what: string) =>
	inSmallWindows(page, async (width, text) => {
		await expectNoOverflow(page, `${what} at ${width}, text ${text}`);
		await checkPage(page);
	});

async function openVehicles(page: Page): Promise<void> {
	await openMore(page);
	await page.getByRole('main').getByRole('link', { name: 'Fahrzeuge', exact: true }).click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
}

async function openVehicle(page: Page, name: string): Promise<void> {
	await openVehicles(page);
	await row(page, name).click();
	await expect(pageTitle(page, name)).toBeVisible();
}

test('the wizard ends with the first vehicle, which is ready to use', async ({ page }) => {
	// Signed out: no file of the app names its version (only signed-in users see it, in the settings).
	const { version } = JSON.parse(
		readFileSync(new URL('../package.json', import.meta.url), 'utf8')
	) as { version: string };
	await page.goto('/login');
	const naming = await page.evaluate(async (wanted) => {
		const worker = await (await fetch('/service-worker.js')).text();
		const files = [...new Set(worker.match(/_app\/immutable\/[\w./-]+\.(?:js|css)/g) ?? [])];
		const found = worker.includes(wanted) ? ['/service-worker.js'] : [];
		for (const file of [
			...files.map((name) => `/${name}`),
			'/',
			'/api/v1/instance',
			'/api/v1/health',
			'/api/v1/me'
		]) {
			if ((await (await fetch(file)).text()).includes(wanted)) found.push(file);
		}
		return { found, files: files.length };
	}, version);
	expect(naming.files).toBeGreaterThan(10);
	expect(naming.found).toEqual([]);

	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await expect(pageTitle(page, 'Dein erstes Fahrzeug')).toBeVisible();
	await expect(field(page, 'Währung')).toHaveValue('CHF');
	await checkPage(page);

	// The fuel type is asked for, never guessed; the vehicle type starts with the most common one.
	await expect(choice(page, 'Treibstoff').locator('option:checked')).toHaveText('Bitte wählen');
	await expect(choice(page, 'Fahrzeugart').locator('option:checked')).toHaveText('Auto');
	await field(page, 'Name').fill('Kombi');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(page.getByText('Bitte wähle etwas aus.', { exact: true })).toBeVisible();
	await chooseFuel(page, 'Diesel');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expectHome(page);
	await expect(pill(page)).toHaveAccessibleName('Kombi: Fahrzeug wechseln');
	await expect(page.getByText('Erfasse den ersten Tankstopp für Kombi.')).toBeVisible();

	const created = await call(page, 'POST', '/invitations', { note: null });
	expect(created.status).toBe(201);
	invitation = created.json.link;
});

test('a new user adds vehicles: from the dashboard, from the form for a stop and from the list', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles$/);
	await page.goto(invitation);
	await field(page, 'Benutzername').fill(driver);
	await field(page, 'Passwort').fill(driverPassword);
	await field(page, 'Passwort wiederholen').fill(driverPassword);
	await button(page, 'Konto anlegen').click();

	// No wizard and no vehicle.
	await expectHome(page);
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	const addOwn = page.getByRole('link', { name: 'Eigenes Fahrzeug hinzufügen', exact: true });
	await addOwn.click();
	await expect(pageTitle(page, 'Neues Fahrzeug')).toBeVisible();
	await expect(page).toHaveURL(/\/vehicles\/new$/);
	await expect(page.getByRole('navigation', { name: 'Hauptnavigation' })).toHaveCount(0);
	// The currency is the instance's; what is optional is folded away.
	await expect(field(page, 'Währung')).toHaveValue('CHF');
	await expect(field(page, 'Tankgröße in Litern')).toBeHidden();
	await checkPage(page);

	await field(page, 'Name').fill('Kleinwagen');
	await chooseFuel(page, 'Benzin');
	await page.getByText('Weitere Angaben (optional)', { exact: true }).click();
	await field(page, 'Kennzeichen').fill('zh 123 456');
	await field(page, 'Tankgröße in Litern').fill('5000');
	await checkPage(page);
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(
		page.getByText('Mehr als 0 und höchstens 1000 Liter.', { exact: true })
	).toBeVisible();
	await field(page, 'Tankgröße in Litern').fill('42,5');
	await button(page, 'Fahrzeug hinzufügen').click();

	// Back on the dashboard, with the vehicle ready to use.
	await expectHome(page);
	await expect(page.getByText('„Kleinwagen“ ist angelegt.', { exact: true })).toBeVisible();
	await expect(pill(page)).toHaveAccessibleName('Kleinwagen: Fahrzeug wechseln');
	await openVehicles(page);
	await expect(row(page, 'Kleinwagen')).toContainText('Benzin · dein Fahrzeug · Standard');
	await expect(row(page, 'Kleinwagen')).toContainText('ZH 123 456');
	await checkPage(page);

	// From the list: a second vehicle does not take the default's place unless asked to.
	const addAnother = page.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true });
	await addAnother.click();
	await field(page, 'Name').fill('Reisebus');
	await chooseFuel(page, 'Diesel');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByText('„Reisebus“ ist angelegt.', { exact: true })).toBeVisible();
	await expect(row(page, 'Reisebus')).toContainText('Diesel · dein Fahrzeug');
	await expect(row(page, 'Reisebus')).not.toContainText('Standard');
	// "Back" still leads to the tab the list was opened from.
	await button(page, 'Zurück').click();
	await expectMore(page);

	// From the vehicle sheet, as the new default.
	await pill(page).click();
	await page
		.getByRole('dialog')
		.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true })
		.click();
	await field(page, 'Name').fill('Roller');
	// The icon follows the type.
	const car = await typeIcon(page).getAttribute('d');
	await choice(page, 'Fahrzeugart').selectOption({ label: 'Moped/Roller' });
	await expect(typeIcon(page)).not.toHaveAttribute('d', car ?? '');
	// Another fuel can be named. The text is dropped with another choice, but comes back until it is saved.
	await expect(otherFuel(page)).toHaveCount(0);
	await chooseFuel(page, 'Anderer Treibstoff');
	await expect(otherFuel(page)).toHaveValue('');
	await otherFuel(page).fill(' E85 ');
	await chooseFuel(page, 'Benzin');
	await expect(otherFuel(page)).toHaveCount(0);
	await chooseFuel(page, 'Anderer Treibstoff');
	await expect(otherFuel(page)).toHaveValue(' E85 ');
	await checkSmallWindows(page, 'form with another fuel');
	await page.getByRole('switch', { name: 'Als Standardfahrzeug verwenden', exact: true }).check();
	await checkPage(page);
	await button(page, 'Fahrzeug hinzufügen').click();
	await expectMore(page);
	await expect(pill(page)).toHaveAccessibleName('Roller: Fahrzeug wechseln');
	await openVehicle(page, 'Roller');
	await expect(page.getByText('E85 · dein Fahrzeug · Standard', { exact: true })).toBeVisible();
	await expect(page.getByText('Moped/Roller', { exact: true })).toBeVisible();
	await expect(page.getByText('Anderer Treibstoff', { exact: true })).toHaveCount(0);

	// From the form for a stop, without any vehicle.
	const vehicles = await call(page, 'GET', '/vehicles');
	for (const vehicle of vehicles.json) {
		expect((await call(page, 'DELETE', `/vehicles/${vehicle.id}`)).status).toBe(204);
	}
	await page.goto('/add');
	await addOwn.click();
	await field(page, 'Name').fill('Kombi');
	await chooseFuel(page, 'Benzin');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(page).toHaveURL(/\/add$/);
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toHaveCount(0);
});

test('the owner edits a vehicle, also when it changed meanwhile', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+$/);
	await signIn(page, driver, driverPassword);
	await openVehicle(page, 'Kombi');
	const path = new URL(page.url()).pathname;
	await checkPage(page);
	await button(page, 'Angaben bearbeiten').click();
	await expect(pageTitle(page, 'Fahrzeug bearbeiten')).toBeVisible();
	await expect(pageTitle(page, 'Fahrzeug bearbeiten')).toBeFocused();
	await checkPage(page);

	// The back gesture and "Cancel" close the form and change nothing.
	await field(page, 'Name').fill('Verworfen');
	await page.goBack();
	await expect(pageTitle(page, 'Kombi')).toBeVisible();
	await button(page, 'Angaben bearbeiten').click();
	await expect(field(page, 'Name')).toHaveValue('Kombi');
	await button(page, 'Abbrechen').click();
	await expect(pageTitle(page, 'Kombi')).toBeVisible();

	await button(page, 'Angaben bearbeiten').click();
	await field(page, 'Tankgröße in Litern').fill('viel');
	await button(page, 'Speichern').click();
	await expect(page.getByText('Bitte gib eine Zahl ein.', { exact: true })).toBeVisible();
	await field(page, 'Tankgröße in Litern').fill('55,5');
	await field(page, 'Kaufdatum').fill('2024-02-29');
	await field(page, 'Kilometerstand beim Kauf').fill("12'345");
	await button(page, 'Speichern').click();
	await expect(pageTitle(page, 'Kombi')).toBeVisible();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(page.getByText('55.5 l', { exact: true })).toBeVisible();
	await expect(page.getByText(/^12['’]345 km$/)).toBeVisible();
	await expect(page.getByText('29.02.2024', { exact: true })).toBeVisible();

	// Another device changes the name and the fuel type while this one changes the name.
	await button(page, 'Angaben bearbeiten').click();
	await field(page, 'Name').fill('Familienauto');
	const elsewhere = async (name: string, fuel: string, other: string | null = null) => {
		const vehicle = (await call(page, 'GET', path)).json;
		const saved = await call(page, 'PUT', path, {
			version: vehicle.version,
			name,
			vehicle_type: vehicle.vehicle_type,
			fuel_type: fuel,
			fuel_type_other: other,
			currency: vehicle.currency,
			tank_capacity_l: vehicle.tank_capacity_l,
			purchase_date: vehicle.purchase_date,
			purchase_odometer_km: vehicle.purchase_odometer_km
		});
		expect(saved.status).toBe(200);
	};
	await elsewhere('Reisewagen', 'diesel');
	await button(page, 'Speichern').click();
	await expect(page.getByRole('alert')).toContainText('inzwischen an anderer Stelle geändert');
	await expect(field(page, 'Name')).toHaveValue('Familienauto');
	await expect(
		page.getByText('Gespeichert ist jetzt: Reisewagen. Im Formular steht noch deine Eingabe.')
	).toBeVisible();
	await expect(
		page.getByText('Gespeichert ist jetzt: Diesel. Steht so auch im Formular.')
	).toBeVisible();
	await expect(choice(page, 'Treibstoff').locator('option:checked')).toHaveText('Diesel');
	await expect(field(page, 'Tankgröße in Litern')).toHaveValue('55.5');
	await checkPage(page);
	// Saving again keeps both changes.
	await button(page, 'Speichern').click();
	await expect(pageTitle(page, 'Familienauto')).toBeVisible();
	await expect(page.getByText('Diesel · dein Fahrzeug · Standard', { exact: true })).toBeVisible();

	// The other way: drop one's own input.
	await button(page, 'Angaben bearbeiten').click();
	await field(page, 'Name').fill('Verworfen');
	await elsewhere('Kombi', 'diesel');
	await button(page, 'Speichern').click();
	await button(page, 'Aktuelle Werte übernehmen').click();
	await expect(field(page, 'Name')).toHaveValue('Kombi');
	await expect(page.getByRole('alert')).toHaveCount(0);

	// The name of another fuel, typed here and elsewhere.
	await chooseFuel(page, 'Anderer Treibstoff');
	await otherFuel(page).fill('HVO100');
	await elsewhere('Kombi', 'other', 'E10');
	await button(page, 'Speichern').click();
	await expect(
		page.getByText('Gespeichert ist jetzt: E10. Im Formular steht noch deine Eingabe.')
	).toBeVisible();
	await expect(otherFuel(page)).toHaveValue('HVO100');
	await choice(page, 'Fahrzeugart').selectOption({ label: 'Motorrad' });
	await button(page, 'Speichern').click();
	await expect(page.getByText('HVO100 · dein Fahrzeug · Standard', { exact: true })).toBeVisible();
	await expect(page.getByText('Motorrad', { exact: true })).toBeVisible();
	await button(page, 'Angaben bearbeiten').click();
	await expect(otherFuel(page)).toHaveValue('HVO100');

	// There are no fuel stops yet that lock the currency, so the server's answer is made up here.
	await page.route('**/api/v1/vehicles/*', (route) =>
		route.request().method() === 'PUT'
			? route.fulfill({
					status: 409,
					contentType: 'application/problem+json',
					body: JSON.stringify({ status: 409, code: 'currency_locked' })
				})
			: route.continue()
	);
	await field(page, 'Währung').fill('EUR');
	await field(page, 'Name').fill('Ferienauto');
	await button(page, 'Speichern').click();
	await expect(
		page.getByText(
			'Die Währung lässt sich nicht mehr ändern, weil das Fahrzeug schon Tankstopps hat.'
		)
	).toBeVisible();
	await expect(field(page, 'Währung')).toHaveValue('CHF');
	await expect(field(page, 'Name')).toHaveValue('Ferienauto');
	await page.unroute('**/api/v1/vehicles/*');
	await button(page, 'Abbrechen').click();
	await expect(pageTitle(page, 'Kombi')).toBeVisible();

	// Small windows and very large text, on the page and in the form.
	await inSmallWindows(page, async (width, text) => {
		await expectNoOverflow(page, `vehicle at ${width}, text ${text}`);
		await button(page, 'Angaben bearbeiten').click();
		await expectNoOverflow(page, `form at ${width}, text ${text}`);
		await button(page, 'Abbrechen').click();
		await button(page, 'Fahrzeug löschen').click();
		await expectNoOverflow(page, `dialog at ${width}, text ${text}`);
		await checkPage(page);
		await button(page, 'Schließen').click();
		await expect(page.getByRole('dialog')).toHaveCount(0);
	});
});

test('plates: add, change, order, remove, at most ten', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/plates(\/[\w-]+)?$/);
	await signIn(page, driver, driverPassword);
	await openVehicle(page, 'Kombi');
	const path = new URL(page.url()).pathname;
	await expect(page.getByText('Kein Kennzeichen', { exact: true })).toBeVisible();

	const add = async (plate: string, note = '') => {
		await button(page, 'Kennzeichen hinzufügen').click();
		await expect(pageTitle(page, 'Neues Kennzeichen')).toBeVisible();
		await field(page, 'Kennzeichen').fill(plate);
		await field(page, 'Notiz (optional)').fill(note);
		await button(page, 'Speichern').click();
	};
	await add('zh 1', 'Sommer');
	await expect(page.getByText('ZH 1 hinzugefügt.', { exact: true })).toBeVisible();
	await add('ZH 1');
	await expect(
		page.getByText('Dieses Kennzeichen hat das Fahrzeug schon.', { exact: true })
	).toBeVisible();
	await checkPage(page);
	await field(page, 'Kennzeichen').fill('ZH 2');
	await button(page, 'Speichern').click();
	await expect(page.getByText('ZH 2 hinzugefügt.', { exact: true })).toBeVisible();
	await add('ZH 3');
	await expect(page.getByText('ZH 3 hinzugefügt.', { exact: true })).toBeVisible();
	await checkPage(page);

	// Order: the focus follows the plate.
	const plates = () =>
		page
			.getByRole('button', { name: / bearbeiten$/ })
			.evaluateAll((all) =>
				all
					.map(
						(item) => item.getAttribute('aria-label')?.replace(/( Sommer)? bearbeiten$/, '') ?? ''
					)
					.filter((name) => name.startsWith('ZH'))
			);
	await expect(button(page, 'ZH 1 nach oben')).toBeDisabled();
	await button(page, 'ZH 3 nach oben').click();
	await expect.poll(plates).toEqual(['ZH 1', 'ZH 3', 'ZH 2']);
	await expect(button(page, 'ZH 3 nach oben')).toBeFocused();
	await button(page, 'ZH 3 nach oben').click();
	await expect.poll(plates).toEqual(['ZH 3', 'ZH 1', 'ZH 2']);
	await expect(button(page, 'ZH 3 nach unten')).toBeFocused();
	await page.reload();
	await expect.poll(plates).toEqual(['ZH 3', 'ZH 1', 'ZH 2']);

	// Change and remove.
	await button(page, 'ZH 1 Sommer bearbeiten').click();
	await expect(field(page, 'Notiz (optional)')).toHaveValue('Sommer');
	await field(page, 'Kennzeichen').fill('zh 11');
	await button(page, 'Speichern').click();
	await expect(page.getByText('ZH 11 gespeichert.', { exact: true })).toBeVisible();
	await expect.poll(plates).toEqual(['ZH 3', 'ZH 11', 'ZH 2']);
	await button(page, 'ZH 2 bearbeiten').click();
	await button(page, 'Kennzeichen entfernen').click();
	await expect(page.getByText('ZH 2 entfernt.', { exact: true })).toBeVisible();
	await expect.poll(plates).toEqual(['ZH 3', 'ZH 11']);

	// The last free place is taken on another device: the server's limit arrives as a sentence.
	for (let i = 4; i <= 10; i += 1) {
		expect((await call(page, 'POST', `${path}/plates`, { plate: `ZH 10${i}` })).status).toBe(201);
	}
	await button(page, 'Kennzeichen hinzufügen').click();
	expect((await call(page, 'POST', `${path}/plates`, { plate: 'ZH 1011' })).status).toBe(201);
	await field(page, 'Kennzeichen').fill('ZH 99');
	await button(page, 'Speichern').click();
	const limit = page.getByText('Ein Fahrzeug kann höchstens 10 Kennzeichen haben.');
	await expect(limit).toBeVisible();
	await expect(field(page, 'Kennzeichen')).toHaveValue('ZH 99');
	await page.reload();
	await expect.poll(async () => (await plates()).length).toBe(10);
	await expect(button(page, 'Kennzeichen hinzufügen')).toHaveCount(0);
	await expect(limit).toBeVisible();
	await page.setViewportSize({ width: 320, height: 568 });
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
	});
	await expectNoOverflow(page, 'plates at 320, text 200%');
});

test('settings for new vehicles, choosing the default vehicle, deleting it', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+$/);
	await signIn(page, driver, driverPassword);

	// Settings: the currency of new vehicles. With one vehicle there is no default to choose.
	await openFromMore(page, 'Einstellungen');
	await expect(page.getByRole('combobox', { name: 'Standardfahrzeug', exact: true })).toHaveCount(
		0
	);
	await field(page, 'Währung für neue Fahrzeuge').fill('eu');
	await button(page, 'Fahrzeugeinstellungen speichern').click();
	await expect(page.getByText(/^Unbekannter Währungscode/)).toBeVisible();
	await field(page, 'Währung für neue Fahrzeuge').fill('eur');
	await button(page, 'Fahrzeugeinstellungen speichern').click();
	await expect(page.getByText('Einstellung gespeichert.', { exact: true })).toBeVisible();
	await openVehicles(page);
	await page.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true }).click();
	await expect(field(page, 'Währung')).toHaveValue('EUR');
	await field(page, 'Name').fill('Zweitwagen');
	await chooseFuel(page, 'Benzin');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(row(page, 'Zweitwagen')).toBeVisible();

	await openFromMore(page, 'Einstellungen');
	const chosen = page.getByLabel('Standardfahrzeug', { exact: true });
	await expect(chosen.locator('option:checked')).toHaveText('Kombi');
	await chosen.selectOption({ label: 'Zweitwagen' });
	await button(page, 'Fahrzeugeinstellungen speichern').click();
	await expect(page.getByText('Einstellung gespeichert.', { exact: true })).toBeVisible();
	await checkPage(page);

	// On the vehicle's page.
	await openVehicle(page, 'Kombi');
	await button(page, 'Als Standardfahrzeug verwenden').click();
	await expect(
		page.getByText('Das ist jetzt dein Standardfahrzeug.', { exact: true })
	).toBeVisible();
	await expect(button(page, 'Als Standardfahrzeug verwenden')).toHaveCount(0);

	// Deleting asks first; Escape, "Cancel" and the back gesture leave everything as it is.
	const dialog = page.getByRole('dialog', { name: '„Kombi“ löschen?', exact: true });
	await button(page, 'Fahrzeug löschen').click();
	await expect(dialog).toContainText('auch für alle, mit denen es geteilt ist');
	await checkPage(page);
	await page.keyboard.press('Escape');
	await expect(dialog).toBeHidden();
	await expect(button(page, 'Fahrzeug löschen')).toBeFocused();
	await button(page, 'Fahrzeug löschen').click();
	await page.goBack();
	await expect(dialog).toBeHidden();
	await expect(pageTitle(page, 'Kombi')).toBeVisible();

	// The only vehicle left takes the default's place.
	const deleted = page.url();
	await button(page, 'Fahrzeug löschen').click();
	await dialog.getByRole('button', { name: 'Fahrzeug löschen', exact: true }).click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByText('„Kombi“ ist gelöscht.', { exact: true })).toBeVisible();
	await expect(row(page, 'Kombi')).toHaveCount(0);
	await expect(row(page, 'Zweitwagen')).toContainText('Standard');
	await button(page, 'Zurück').click();
	await expectMore(page);
	await expect(pill(page)).toHaveAccessibleName('Zweitwagen: Fahrzeug wechseln');

	// Its old address says that it is gone.
	await page.goto(deleted);
	await expect(
		page.getByText('Dieses Fahrzeug gibt es nicht (mehr)', { exact: true })
	).toBeVisible();
	await checkPage(page);
	await page.getByRole('link', { name: 'Zu deinen Fahrzeugen', exact: true }).click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();

	// Deleted on another device while its form is open here.
	await row(page, 'Zweitwagen').click();
	await button(page, 'Angaben bearbeiten').click();
	const gone = new URL(page.url()).pathname;
	expect((await call(page, 'DELETE', gone)).status).toBe(204);
	await button(page, 'Speichern').click();
	await expect(
		page.getByText('Dieses Fahrzeug gibt es nicht (mehr)', { exact: true })
	).toBeVisible();
	await button(page, 'Zurück').click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
});

test('members and read-only members see a shared vehicle without the owner’s controls', async ({
	page
}) => {
	await signIn(page, driver, driverPassword);
	const made = await call(page, 'POST', '/vehicles', { name: 'Leihwagen', fuel_type: 'cng' });
	expect(made.status).toBe(201);
	expect(
		(
			await call(page, 'POST', `/vehicles/${made.json.id}/plates`, {
				plate: 'BE 1',
				note: 'Winter'
			})
		).status
	).toBe(201);

	for (const [role, label] of [
		['member', 'Mitglied'],
		['read_only', 'Nur lesen']
	]) {
		await page.route('**/api/v1/vehicles', async (route) => {
			const response = await route.fetch();
			const vehicles = (await response.json()) as object[];
			await route.fulfill({
				response,
				json: vehicles.map((vehicle) => ({ ...vehicle, role, owner_display_name: 'Alex' }))
			});
		});
		await page.reload();
		await openVehicles(page);
		await expect(row(page, 'Leihwagen')).toContainText('Erdgas (CNG) · geteilt von Alex');
		await expect(row(page, 'Leihwagen').getByText(label, { exact: true })).toBeVisible();
		await checkPage(page);
		await row(page, 'Leihwagen').click();
		await expect(pageTitle(page, 'Leihwagen')).toBeVisible();
		await expect(page.getByText(label, { exact: true })).toBeVisible();
		await expect(page.getByText('Nur Alex kann diese Angaben ändern.')).toBeVisible();
		await expect(page.getByText('BE 1', { exact: true })).toBeVisible();
		await expect(page.getByText('Winter', { exact: true })).toBeVisible();
		// Only "Back": nothing to edit, order, add or delete.
		await expect(page.getByRole('main').getByRole('button')).toHaveCount(1);
		await checkPage(page);
		await page.unroute('**/api/v1/vehicles');
	}
});
