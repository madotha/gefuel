import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, phoneLayout, test } from './fixtures.ts';
import {
	expectHome,
	expectMore,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	backToMore,
	expectVehicle,
	moreList,
	openFromMore,
	openMore,
	signIn
} from './totp-flow.ts';

/**
 * The vehicle pages. The tests run in this order on one fresh database (./dev e2e recreates it before this file runs):
 * the admin adds a vehicle in the wizard and invites someone, whose vehicles the later tests change. Ten strict requests,
 * as many as one minute allows.
 *
 * Shared vehicles: the last test looks at one as a member. Sharing itself has its own file (sharing.spec.ts); that the
 * server allows each role only what it may is tested in backend/crates/gefuel/tests/vehicles.rs.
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
/** The row with the vehicle type, and the sheet it opens. */
const kindRow = (page: Page) => page.getByRole('button', { name: /^Fahrzeugart / });
const kinds = (page: Page) => page.getByRole('dialog', { name: 'Fahrzeugart', exact: true });
const kind = (page: Page, name: string) => kinds(page).getByRole('radio', { name, exact: true });
/** One tap on the row, one on the tile. */
async function chooseKind(page: Page, name: string): Promise<void> {
	await kindRow(page).click();
	await kind(page, name).click();
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toHaveAccessibleName(`Fahrzeugart ${name}`);
	await expect(kindRow(page)).toBeFocused();
}
const iconOf = async (row: Locator) => row.locator('svg path').first().getAttribute('d');
const pill = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ });
/** The teal card on a vehicle's page. */
const card = (page: Page) => page.getByRole('main').locator('.hero');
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
	// The windows are the same on every device: the large phone, with the browser of the small one, would only repeat them.
	if (test.info().project.name === 'phone-large') return;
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
	const list = isDesktop(page) ? moreList(page) : page.getByRole('main');
	await list.getByRole('link', { name: 'Fahrzeuge', exact: true }).click();
	// On the desktop "More" shows the vehicles as well: only the address tells that the page has changed.
	await expect(page).toHaveURL(/\/vehicles$/);
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
}

/** The settings for new vehicles: in the settings, on the desktop below the vehicles. */
const openDefaults = (page: Page) =>
	isDesktop(page) ? openVehicles(page) : openFromMore(page, 'Einstellungen');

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
		// Also while a release is in preparation: without "-dev".
	}, version.split('-')[0]);
	expect(naming.files).toBeGreaterThan(10);
	expect(naming.found).toEqual([]);

	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await expect(pageTitle(page, 'Dein erstes Fahrzeug')).toBeVisible();
	await expect(field(page, 'Währung')).toHaveValue('CHF');
	await checkPage(page);

	// The fuel type is asked for, never guessed; the vehicle type starts with the most common one.
	await expect(choice(page, 'Treibstoff').locator('option:checked')).toHaveText('Bitte wählen');
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Auto');
	// The picker works in the wizard as in the other forms; its sheet goes back to the same page.
	await field(page, 'Name').fill('Kombi');
	await chooseKind(page, 'Kombi');
	await expect(pageTitle(page, 'Dein erstes Fahrzeug')).toBeVisible();
	await expect(field(page, 'Name')).toHaveValue('Kombi');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(page.getByText('Bitte wähle etwas aus.', { exact: true })).toBeVisible();
	await chooseFuel(page, 'Diesel');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expectHome(page);
	await expectVehicle(page, 'Kombi');
	await expect(page.getByText('Erfasse den ersten Tankstopp für Kombi.')).toBeVisible();

	expect((await call(page, 'GET', '/vehicles')).json[0]).toMatchObject({ vehicle_kind: 'estate' });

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
	await expect(page.getByRole('navigation', { name: 'Hauptnavigation' })).toHaveCount(
		isDesktop(page) ? 1 : 0
	);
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
	await expectVehicle(page, 'Kleinwagen');
	await openVehicles(page);
	await expect(row(page, 'Kleinwagen')).toHaveAccessibleName(
		isDesktop(page)
			? 'Kleinwagen Auto · Benzin · dein Fahrzeug Kennzeichen ZH 123 456 Standard'
			: 'Kleinwagen Benzin · dein Fahrzeug · Standard Kennzeichen ZH 123 456'
	);
	// The type was not touched: a car.
	expect((await call(page, 'GET', '/vehicles')).json[0]).toMatchObject({ vehicle_kind: 'car' });
	await checkPage(page);

	// From the list: a second vehicle does not take the default's place unless asked to.
	const addAnother = page
		.getByRole('main')
		.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true });
	await addAnother.click();
	await field(page, 'Name').fill('Reisebus');
	await chooseFuel(page, 'Diesel');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByText('„Reisebus“ ist angelegt.', { exact: true })).toBeVisible();
	await expect(row(page, 'Reisebus')).toContainText('Diesel · dein Fahrzeug');
	await expect(row(page, 'Reisebus')).not.toContainText('Standard');
	// "Back" still leads to the tab the list was opened from.
	await backToMore(page);

	// From the vehicle sheet (on the desktop: the sidebar), as the new default.
	if (!isDesktop(page)) await pill(page).click();
	await page
		.getByRole(isDesktop(page) ? 'navigation' : 'dialog')
		.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true })
		.click();
	await field(page, 'Name').fill('Roller');
	// The icon follows the type.
	const car = await iconOf(kindRow(page));
	await chooseKind(page, 'Roller / Moped');
	expect(await iconOf(kindRow(page))).not.toBe(car);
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
	await expectVehicle(page, 'Roller');
	await openVehicle(page, 'Roller');
	await expect(card(page)).toContainText('E85 · dein Fahrzeug · Standard');
	await expect(page.getByText('Roller / Moped', { exact: true })).toBeVisible();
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
	// On the desktop the form is a sheet: without a vehicle /add leads to the dashboard, which says the same.
	await expect(page).toHaveURL(isDesktop(page) ? /\/$/ : /\/add$/);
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
	const elsewhere = async (
		name: string,
		fuel: string,
		other: string | null = null,
		kindNow?: string
	) => {
		const vehicle = (await call(page, 'GET', path)).json;
		const saved = await call(page, 'PUT', path, {
			version: vehicle.version,
			name,
			vehicle_kind: kindNow ?? vehicle.vehicle_kind,
			fuel_type: fuel,
			fuel_type_other: other,
			currency: vehicle.currency,
			tank_capacity_l: vehicle.tank_capacity_l,
			purchase_date: vehicle.purchase_date,
			purchase_odometer_km: vehicle.purchase_odometer_km
		});
		expect(saved.status).toBe(200);
	};
	await elsewhere('Reisewagen', 'diesel', null, 'camper');
	await button(page, 'Speichern').click();
	await expect(page.getByRole('alert')).toContainText('inzwischen an anderer Stelle geändert');
	await expect(field(page, 'Name')).toHaveValue('Familienauto');
	await expect(
		page.getByText('Gespeichert ist jetzt: Reisewagen. Im Formular steht noch deine Eingabe.')
	).toBeVisible();
	await expect(
		page.getByText('Gespeichert ist jetzt: Diesel. Steht so auch im Formular.')
	).toBeVisible();
	await expect(
		page.getByText('Gespeichert ist jetzt: Wohnmobil. Steht so auch im Formular.')
	).toBeVisible();
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Wohnmobil');
	await expect(choice(page, 'Treibstoff').locator('option:checked')).toHaveText('Diesel');
	await expect(field(page, 'Tankgröße in Litern')).toHaveValue('55.5');
	await checkPage(page);
	// Saving again keeps both changes.
	await button(page, 'Speichern').click();
	await expect(pageTitle(page, 'Familienauto')).toBeVisible();
	await expect(card(page)).toContainText('Diesel · dein Fahrzeug · Standard');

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
	await chooseKind(page, 'Traktor');
	await elsewhere('Kombi', 'other', 'E10', 'pickup');
	await button(page, 'Speichern').click();
	await expect(
		page.getByText('Gespeichert ist jetzt: E10. Im Formular steht noch deine Eingabe.')
	).toBeVisible();
	await expect(otherFuel(page)).toHaveValue('HVO100');
	// The type was chosen on both devices too: this one's choice stays in the form.
	await expect(
		page.getByText('Gespeichert ist jetzt: Pick-up. Im Formular steht noch deine Eingabe.')
	).toBeVisible();
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Traktor');
	await chooseKind(page, 'Motorrad');
	await button(page, 'Speichern').click();
	await expect(card(page)).toContainText('HVO100 · dein Fahrzeug · Standard');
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
		await kindRow(page).click();
		await expect(kinds(page)).toBeVisible();
		await expectNoOverflow(page, `vehicle types at ${width}, text ${text}`);
		await checkPage(page);
		await kinds(page).getByRole('button', { name: 'Schließen', exact: true }).click();
		await expect(kinds(page)).toHaveCount(0);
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
	await openDefaults(page);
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
	await page
		.getByRole('main')
		.getByRole('link', { name: 'Fahrzeug hinzufügen', exact: true })
		.click();
	await expect(field(page, 'Währung')).toHaveValue('EUR');
	await field(page, 'Name').fill('Zweitwagen');
	await chooseFuel(page, 'Benzin');
	await button(page, 'Fahrzeug hinzufügen').click();
	await expect(row(page, 'Zweitwagen')).toBeVisible();

	await openDefaults(page);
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
	await backToMore(page);
	await expectVehicle(page, 'Zweitwagen');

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

test('the vehicle types: a sheet of pictures, by touch and with the keyboard', async ({ page }) => {
	await signIn(page, driver, driverPassword);
	await page.goto('/vehicles/new');
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Auto');
	await expect(kindRow(page)).toHaveAttribute('aria-haspopup', 'dialog');
	await field(page, 'Name').fill('Bleibt stehen');

	// Fifteen, in three columns, the chosen one marked by more than its colour.
	await kindRow(page).click();
	const all = kinds(page).getByRole('radio');
	await expect(all).toHaveCount(15);
	await expect(kinds(page).getByRole('radiogroup', { name: 'Fahrzeugart' })).toBeVisible();
	const lefts = await all.evaluateAll((tiles) => [
		...new Set(tiles.map((tile) => Math.round(tile.getBoundingClientRect().left)))
	]);
	expect(lefts).toHaveLength(3);
	await expect(kinds(page).getByRole('radio', { checked: true })).toHaveAccessibleName('Auto');
	expect(await kind(page, 'Auto').locator('svg').count()).toBe(2);
	expect(await kind(page, 'Kombi').locator('svg').count()).toBe(1);
	await checkPage(page);

	// Closed without a choice: the back gesture, the close button, Escape, a tap beside the sheet.
	await page.goBack();
	await expect(kinds(page)).toHaveCount(0);
	await kindRow(page).click();
	await kinds(page).getByRole('button', { name: 'Schließen', exact: true }).click();
	await expect(kinds(page)).toHaveCount(0);
	await kindRow(page).click();
	await expect(kinds(page)).toBeVisible();
	await page.mouse.click(10, 10);
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toBeFocused();
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Auto');

	// The keyboard: Tab leads to the chosen tile, the arrows move by tile and by row, Enter chooses.
	await page.keyboard.press('Enter');
	await expect(kinds(page)).toBeVisible();
	await page.keyboard.press('Tab');
	await page.keyboard.press('Tab');
	await expect(kind(page, 'Auto')).toBeFocused();
	for (const [key, name] of [
		['ArrowRight', 'Kleinwagen'],
		['ArrowDown', 'SUV'],
		['ArrowLeft', 'Kombi'],
		['ArrowUp', 'Auto'],
		['ArrowUp', 'Auto'],
		['ArrowLeft', 'Andere'],
		['ArrowDown', 'Andere'],
		['ArrowRight', 'Auto'],
		['End', 'Andere'],
		['Home', 'Auto'],
		['ArrowDown', 'Kombi']
	]) {
		await page.keyboard.press(key);
		await expect(kind(page, name), key).toBeFocused();
	}
	// Moving is not choosing, and Tab leaves the group but not the sheet.
	await expect(kind(page, 'Auto')).toHaveAttribute('aria-checked', 'true');
	await page.keyboard.press('Tab');
	await expect(kinds(page).getByRole('button', { name: 'Schließen', exact: true })).toBeFocused();
	await page.keyboard.press('Shift+Tab');
	await expect(kind(page, 'Kombi')).toBeFocused();
	await page.keyboard.press('Escape');
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Auto');
	await page.keyboard.press('Space');
	await expect(kinds(page)).toBeVisible();
	await page.keyboard.press('Tab');
	await page.keyboard.press('Tab');
	await page.keyboard.press('End');
	await page.keyboard.press('Enter');
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toBeFocused();
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Andere');

	// Two taps before the sheet is gone choose once and go back once: the form is still there with what was typed.
	await kindRow(page).click();
	await kind(page, 'Cabrio / Sportwagen').evaluate((tile: HTMLElement) => {
		tile.click();
		tile.click();
	});
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toHaveAccessibleName('Fahrzeugart Cabrio / Sportwagen');
	await expect(field(page, 'Name')).toHaveValue('Bleibt stehen');

	// Opened again the moment it closed, it stays open: the browser reports the closing late.
	await kindRow(page).click();
	const stays = await kinds(page).evaluate(async (dialog: HTMLDialogElement) => {
		const row = document.querySelector<HTMLElement>('main button[aria-haspopup="dialog"]');
		const reopened = new Promise<void>((done) => {
			new MutationObserver((_, observer) => {
				if (dialog.open) return;
				observer.disconnect();
				row?.click();
				done();
			}).observe(dialog, { attributes: true });
		});
		history.back();
		await reopened;
		await new Promise((done) => setTimeout(done, 300));
		return dialog.open;
	});
	expect(stays).toBe(true);
	await page.keyboard.press('Escape');
	await expect(kinds(page)).toHaveCount(0);

	// Low windows: it scrolls inside the sheet, and the chosen tile is in view.
	await chooseKind(page, 'Andere');
	const before = page.viewportSize();
	for (const [width, height, text] of [
		[320, 568, '100%'],
		[375, 667, '100%'],
		[375, 667, '200%'],
		[320, 568, '200%']
	] as const) {
		const what = `at ${width}x${height}, text ${text}`;
		await page.setViewportSize({ width, height });
		await page.evaluate((size) => {
			document.documentElement.style.fontSize = size;
		}, text);
		await kindRow(page).click();
		await expect(kind(page, 'Andere'), what).toBeInViewport();
		const box = await kinds(page).boundingBox();
		expect(box?.height, what).toBeLessThanOrEqual(height * 0.88 + 1);
		await expectNoOverflow(page, what);
		// No name is wider than its tile.
		const cut = await all.evaluateAll((tiles) =>
			tiles
				.filter((tile) => tile.scrollWidth > tile.clientWidth)
				.map((tile) => tile.textContent?.trim())
		);
		expect(cut, what).toEqual([]);
		await checkPage(page);
		await kind(page, 'Andere').click();
		await expect(kinds(page)).toHaveCount(0);
	}
	if (before) await page.setViewportSize(before);
});

test('the plate badge: one, several, none and a long one, in the list, the sheet and on the page', async ({
	page
}) => {
	await phoneLayout(page);
	await signIn(page, driver, driverPassword);
	const long = 'WOB-LT 1234 H 04-10X';
	for (const [name, type, plates] of [
		['Familienkombi', 'estate', ['ZH 123 456', 'ZH 7', 'ZH 8']],
		['Roadster', 'convertible', ['ZH 4711', 'ZH 4712']],
		['Stadtroller', 'moped', []],
		['Oldtimer', 'tractor', [long]]
	] as const) {
		const made = await call(page, 'POST', '/vehicles', {
			name,
			vehicle_kind: type,
			fuel_type: 'petrol'
		});
		expect(made.status).toBe(201);
		for (const plate of plates) {
			const added = await call(page, 'POST', `/vehicles/${made.json.id}/plates`, { plate });
			expect(added.status).toBe(201);
		}
	}
	const spoken: [string, string][] = [
		['Familienkombi', ' Kennzeichen ZH 123 456, 2 weitere'],
		['Roadster', ' Kennzeichen ZH 4711, 1 weiteres'],
		['Stadtroller', ''],
		['Oldtimer', ` Kennzeichen ${long}`]
	];

	const badge = (place: Locator, plate: string) => place.getByText(plate, { exact: true });
	const cut = (place: Locator, plate: string) =>
		badge(place, plate).evaluate((element) => element.scrollWidth > element.clientWidth);

	await openVehicles(page);
	for (const [name, plate] of spoken) {
		await expect(row(page, name)).toHaveAccessibleName(
			new RegExp(`^${name} Benzin · dein Fahrzeug( · Standard)?${plate}$`)
		);
	}
	await expect(row(page, 'Familienkombi').getByText('+2', { exact: true })).toBeVisible();
	expect(new Set(await Promise.all(spoken.map(([name]) => iconOf(row(page, name))))).size).toBe(4);
	// No plate, no empty line for it.
	const heightOf = async (name: string) => (await row(page, name).boundingBox())?.height ?? 0;
	expect(await heightOf('Stadtroller')).toBeLessThan(await heightOf('Roadster'));
	expect(await cut(row(page, 'Oldtimer'), long)).toBe(false);
	await checkPage(page);

	// The sheet of the vehicle switcher.
	await backToMore(page);
	await pill(page).click();
	const sheet = page.getByRole('dialog', { name: 'Fahrzeug wählen', exact: true });
	for (const [name, plate] of spoken) {
		await expect(sheet.getByRole('button', { name: new RegExp(`^${name}`) })).toHaveAccessibleName(
			new RegExp(`^${name} Benzin · dein Fahrzeug( · Standard)?${plate}$`)
		);
	}
	await checkPage(page);
	await sheet.getByRole('button', { name: /^Familienkombi/ }).click();
	await expect(sheet).toHaveCount(0);

	// On the page: the first plate on the teal card, every plate whole in its own section.
	await openVehicle(page, 'Familienkombi');
	await expect(page.getByText('Kennzeichen ZH 123 456, 2 weitere', { exact: true })).toHaveCount(1);
	await expect(page.getByText('ZH 123 456', { exact: true })).toHaveCount(2);
	await expect(page.getByText('Kombi', { exact: true })).toBeVisible();
	await checkPage(page);
	await openVehicle(page, 'Stadtroller');
	await expect(page.locator('.hero')).toHaveText('Benzin · dein Fahrzeug');
	await openVehicle(page, 'Oldtimer');

	// Small windows and very large text: a long plate is cut where it only names the vehicle, never in its own section.
	await inSmallWindows(page, async (width, text) => {
		await expectNoOverflow(page, `vehicle with a long plate at ${width}, text ${text}`);
		expect(await cut(page.getByRole('list').filter({ hasText: long }), long)).toBe(false);
		await checkPage(page);
	});
	await openVehicles(page);
	await inSmallWindows(page, async (width, text) => {
		await expectNoOverflow(page, `list with plates at ${width}, text ${text}`);
		if (text === '200%') expect(await cut(row(page, 'Oldtimer'), long)).toBe(true);
		await expect(row(page, 'Familienkombi').getByText('+2', { exact: true })).toBeVisible();
		await checkPage(page);
	});
});

test('members and read-only members see a shared vehicle without the owner’s controls', async ({
	page
}) => {
	// The driver shares a vehicle with the admin, who has none of the rights that come with it by being an admin.
	await signIn(page, driver, driverPassword);
	for (const vehicle of (await call(page, 'GET', '/vehicles')).json) {
		expect((await call(page, 'DELETE', `/vehicles/${vehicle.id}`)).status).toBe(204);
	}
	const { json: owner } = await call(page, 'GET', '/me');
	const made = await call(page, 'POST', '/vehicles', { name: 'Leihwagen', fuel_type: 'cng' });
	expect(made.status).toBe(201);
	const path = `/vehicles/${made.json.id}`;
	expect(
		(await call(page, 'POST', `${path}/plates`, { plate: 'BE 1', note: 'Winter' })).status
	).toBe(201);
	const shared = await call(page, 'POST', `${path}/invitations`, { role: 'member' });
	expect(shared.status).toBe(201);
	const sessions = { driver: await page.context().cookies() };
	await page.context().clearCookies();
	await signIn(page, newUsername, newPassword);
	const token = new URL(shared.json.link).hash.slice(1);
	expect((await call(page, 'POST', '/invitations/join', { token })).status).toBe(200);
	const { json: reader } = await call(page, 'GET', '/me');
	const session = await page.context().cookies();

	for (const [role, label] of [
		['member', 'Mitglied'],
		['read_only', 'Nur lesen']
	]) {
		await page.context().addCookies(sessions.driver);
		const changed = await call(page, 'PUT', `${path}/members/${reader.id}`, { role });
		expect(changed.status).toBe(200);
		await page.context().addCookies(session);
		await page.goto('/');
		await openVehicles(page);
		await expect(row(page, 'Leihwagen')).toContainText(
			`Erdgas (CNG) · geteilt von ${owner.display_name}`
		);
		await expect(row(page, 'Leihwagen').getByText(label, { exact: true })).toBeVisible();
		await checkPage(page);
		await row(page, 'Leihwagen').click();
		await expect(pageTitle(page, 'Leihwagen')).toBeVisible();
		await expect(page.getByText(label, { exact: true }).first()).toBeVisible();
		await expect(
			page.getByText(`Nur ${owner.display_name} kann diese Angaben ändern.`)
		).toBeVisible();
		// On the teal card and in the section with the notes.
		await expect(page.getByText('BE 1', { exact: true })).toHaveCount(2);
		await expect(page.getByRole('listitem').filter({ hasText: 'BE 1' })).toBeVisible();
		await expect(page.getByText('Winter', { exact: true })).toBeVisible();
		// Nothing to edit, order, add or delete: only what concerns the reader.
		await expect(page.getByRole('main').getByRole('button')).toHaveText([
			'Zurück',
			'Fahrzeug verlassen',
			/^\s*Tankstopps als CSV exportieren/,
			'Als Standardfahrzeug verwenden'
		]);
		await checkPage(page);
	}
});
