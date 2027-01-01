import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import {
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signIn,
	skipVehicle,
	useVehicle
} from './totp-flow.ts';

/**
 * The desktop's history: the table, the sheet beside it, search and years, and the new stop in a sheet over any page. What
 * happens to the stops themselves is tested in history.spec.ts and add-stop.spec.ts, on the desktop too. The tests run in
 * this order on one fresh database (./dev e2e recreates it before this file runs).
 */

const WIDE = { width: 1440, height: 900 };
const NARROW = { width: 1100, height: 860 };
const BELOW = { width: 1099, height: 860 };
test.use({ viewport: WIDE });

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const place = (page: Page, name: string) =>
	page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name, exact: true });
const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
/** The stops of the table: the link in the first cell is the row for the keyboard. */
const rows = (page: Page) => page.locator('table a[data-stop]');
const heads = async (page: Page) =>
	(await page.getByRole('columnheader').allTextContents()).map((text) => text.trim());
/** The line beside a heading. */
const edge = (page: Page, name: string) =>
	page.getByRole('separator', { name: `Breite der Spalte ${name}`, exact: true });
const sheet = (page: Page, name: string) => page.getByRole('dialog', { name, exact: true });
const search = (page: Page) => page.getByRole('searchbox', { name: 'Tankstopps suchen' });
const year = (page: Page, name: string) => page.getByRole('radio', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const footer = (page: Page) => page.locator('.footer .values');
const message = (page: Page) => page.locator('.messages');
const question = (page: Page, name: string) => sheet(page, name);
const query = (page: Page) => new URL(page.url()).search;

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

const DAY = 86_400_000;
/** Every ten days until ten days ago, so that they lie in two years or more: 60 stops, 500 km and 30 L each. */
const COUNT = 60;
const NAMES = ['Tankhof Lindenau', 'Seeblick Tank', 'Autohof Grenzblick'];
const when = (i: number) => new Date(Date.now() - (COUNT - i) * 10 * DAY);
/** The year of the newest stop at the second station: in January that is still last year. */
const lastYear = when(COUNT - 2).getFullYear();

async function makeStops(page: Page): Promise<void> {
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	expect(made.status).toBe(201);
	for (let i = 0; i < COUNT; i += 1) {
		const stop = await call(page, 'POST', `/vehicles/${made.json.id}/fuel-stops`, {
			occurred_at: when(i).toISOString(),
			odometer_km: String(10_000 + i * 500),
			volume_l: '30',
			price_entry: 'total',
			pump_total: (50 + i / 10).toFixed(2),
			station_name: NAMES[i % 3],
			note: i === 7 ? 'Vor den Ferien' : null
		});
		expect(stop.status, JSON.stringify(stop.json)).toBe(201);
	}
	await call(page, 'POST', '/vehicles', { name: 'Roller', fuel_type: 'petrol', currency: 'CHF' });
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: made.json.id })).status).toBe(200);
}

test('the table with the keyboard: rows, the sheet beside it, its neighbours, and the focus', async ({
	page,
	guard
}) => {
	test.setTimeout(150_000);
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	await makeStops(page);
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(50);
	expect(await heads(page)).toEqual([
		'Tag',
		'Tankstelle',
		'Liter',
		'Literpreis',
		'km-Stand',
		'Verbrauch',
		'Bezahlt'
	]);
	await expect(page.locator('tr.stop').first()).toContainText('6.0 L/100 km');
	await expect(page.locator('tr.month').first()).toContainText(
		/^\S+ \d{4}\s*\d Stopps? · [\d.’']+\s+CHF/
	);
	await checkPage(page);

	// One tab stop; the arrows move the focus, at the end the older ones are loaded.
	const link = (i: number) => rows(page).nth(i);
	await expect(page.locator('table a[tabindex="0"]')).toHaveCount(1);
	await link(0).focus();
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('ArrowDown');
	await expect(link(2)).toBeFocused();
	await page.keyboard.press('ArrowUp');
	await expect(link(1)).toBeFocused();
	await page.keyboard.press('End');
	await expect(rows(page)).toHaveCount(COUNT);
	await page.keyboard.press('Home');
	await expect(link(0)).toBeFocused();
	await page.keyboard.press('ArrowDown');

	// Enter opens it for reading beside the table, which stays; the odometer's column gives way.
	const second = (await link(1).getAttribute('data-stop')) ?? '';
	await page.keyboard.press('Enter');
	const stop = sheet(page, 'Tankstopp');
	await expect(
		stop.getByRole('heading', { level: 2, name: 'Tankstopp', exact: true })
	).toBeFocused();
	await expect(page).toHaveURL(new RegExp(`/history/${second}$`));
	await expect(rows(page)).toHaveCount(COUNT);
	await expect(link(1)).toHaveAttribute('aria-current', 'true');
	// The table measures itself once the sheet has taken its place.
	await expect.poll(() => heads(page)).not.toContain('km-Stand');
	expect(await heads(page)).toContain('Literpreis');
	await expect(stop).toContainText(`${NAMES[(COUNT - 2) % 3]}`);
	await checkPage(page);

	// Its neighbours, with the focus on the arrow; at the end of the list it is dimmed.
	await button(page, 'Neuerer Tankstopp').click();
	await expect(link(0)).toHaveAttribute('aria-current', 'true');
	await expect(button(page, 'Neuerer Tankstopp')).toBeFocused();
	await expect(button(page, 'Neuerer Tankstopp')).toHaveAttribute('aria-disabled', 'true');
	await button(page, 'Älterer Tankstopp').click();
	await button(page, 'Älterer Tankstopp').click();
	await expect(link(2)).toHaveAttribute('aria-current', 'true');
	// However many were shown, Escape and "Back" lead to the table, with the focus on the last one.
	await page.keyboard.press('Escape');
	await expect(stop).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
	await expect(link(2)).toBeFocused();
	await page.locator('tr.stop').nth(4).getByText('30.00').click();
	await expect(stop).toBeVisible();
	await page.locator('tr.stop').nth(5).getByText('30.00').click();
	await expect(link(5)).toHaveAttribute('aria-current', 'true');
	await page.goBack();
	await expect(stop).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
	await expect(link(5)).toBeFocused();

	// Its address works on its own; closing it leads to the table.
	await page.goto(`/history/${second}`);
	await expect(stop).toBeVisible();
	await expect(link(1)).toHaveAttribute('aria-current', 'true');
	await stop.getByRole('button', { name: 'Schließen', exact: true }).click();
	await expect(page).toHaveURL(/\/history$/);
	await expect(link(1)).toBeFocused();

	// Deleted: the focus goes to the row that took its place, and the month counts anew.
	await page.keyboard.press('Home');
	const newest = await link(0).getAttribute('data-stop');
	// Opened and deleted right away: the page may still be asking for it.
	guard.allowFailedLoad(new RegExp(`/fuel-stops/${newest}$`));
	await page.keyboard.press('Enter');
	await button(page, 'Löschen').click();
	await expect(stop).toHaveCount(0);
	await expect(page.locator(`a[data-stop="${newest}"]`)).toHaveCount(0);
	await expect(link(0)).toBeFocused();
	await message(page).getByRole('button', { name: 'Rückgängig', exact: true }).click();
	await expect(page.locator(`a[data-stop="${newest}"]`)).toHaveCount(1);
});

test('unsaved changes: other rows, links, Escape, "Back" and closing ask first', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await place(page, 'Verlauf').click();
	const link = (i: number) => rows(page).nth(i);
	await link(3).click();
	await button(page, 'Bearbeiten').click();
	const form = sheet(page, 'Tankstopp bearbeiten');
	const asked = question(page, 'Änderungen verwerfen?');
	await expect(field(page, 'Liter')).toBeFocused();
	await expect(place(page, 'Kosten')).toBeVisible();
	await checkPage(page);
	// Nothing changed: Escape goes back to reading, another row just opens.
	await page.keyboard.press('Escape');
	await expect(sheet(page, 'Tankstopp')).toBeVisible();
	await button(page, 'Bearbeiten').click();
	await link(4).click();
	await expect(sheet(page, 'Tankstopp')).toBeVisible();
	await expect(link(4)).toHaveAttribute('aria-current', 'true');

	await button(page, 'Bearbeiten').click();
	await field(page, 'Liter').fill('31');
	const ways: [string, () => Promise<unknown>][] = [
		['another row', () => link(1).click()],
		['a link', () => place(page, 'Kosten').click()],
		[
			'another vehicle',
			() =>
				page
					.getByRole('navigation')
					.getByRole('button', { name: /^Roller/ })
					.click()
		],
		['Escape', () => page.keyboard.press('Escape')],
		['Back', () => page.goBack()],
		['Cancel', () => form.getByRole('button', { name: 'Abbrechen', exact: true }).click()],
		['the cross', () => form.getByRole('button', { name: 'Schließen', exact: true }).click()],
		['two steps back', () => page.evaluate(() => history.go(-2))]
	];
	for (const [what, leave] of ways) {
		await leave();
		await expect(asked, what).toBeVisible();
		await asked.getByRole('button', { name: 'Weiter bearbeiten', exact: true }).click();
		await expect(asked, what).toBeHidden();
		await expect(field(page, 'Liter'), what).toHaveValue('31');
		await expect(link(4), what).toHaveAttribute('aria-current', 'true');
	}
	// The form for a new stop lies over it, and what is typed below is still there afterwards.
	await place(page, 'Tankstopp erfassen').click();
	await expect(sheet(page, 'Neuer Tankstopp')).toBeVisible();
	await expect(form).toBeHidden();
	await page.keyboard.press('Escape');
	await expect(sheet(page, 'Neuer Tankstopp')).toHaveCount(0);
	await expect(field(page, 'Liter')).toHaveValue('31');
	// A window that gets narrower and wider again keeps it too.
	await page.setViewportSize(BELOW);
	await expect(pageTitle(page, 'Tankstopp bearbeiten')).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('31');
	await page.setViewportSize(WIDE);
	await expect(form).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('31');
	// Discarded: on to where the user wanted to go.
	await link(1).click();
	await asked.getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expect(link(1)).toHaveAttribute('aria-current', 'true');
	await expect(sheet(page, 'Tankstopp')).toContainText('30.00');
	await button(page, 'Bearbeiten').click();
	await field(page, 'Liter').fill('32');
	await place(page, 'Kosten').click();
	await asked.getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expect(pageTitle(page, 'Kosten')).toBeVisible();

	// Enter saves from any field; the consumption counts along, and the table shows the new values.
	await place(page, 'Verlauf').click();
	await link(1).click();
	await button(page, 'Bearbeiten').click();
	await expect(footer(page)).toContainText(/Verbrauch\s*6\.0\s*L\/100 km/);
	await field(page, 'Liter').fill('35');
	await expect(footer(page)).toContainText(/Verbrauch\s*7\.0\s*L\/100 km/);
	await page.keyboard.press('Enter');
	await expect(message(page)).toContainText('Gespeichert');
	await expect(sheet(page, 'Tankstopp')).toContainText('35.00');
	await expect(page.locator('tr.stop').nth(1)).toContainText('7.0 L/100 km');
	await expect(
		sheet(page, 'Tankstopp').getByRole('heading', { level: 2, name: 'Tankstopp', exact: true })
	).toBeFocused();
});

test('search and years: in the address, after a reload and with "Back"; empty; overtaken; offline', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\//);
	await signIn(page, newUsername, newPassword);
	await place(page, 'Verlauf').click();
	const status = page.getByRole('main').getByRole('status');
	await search(page).fill('seeblick');
	await expect(status.filter({ hasText: '20 Tankstopps gefunden: 605.00 L' })).toBeVisible();
	await expect(rows(page)).toHaveCount(20);
	await expect.poll(() => query(page)).toBe('?q=seeblick');
	await checkPage(page);
	await year(page, String(lastYear)).check({ force: true });
	await expect.poll(() => query(page)).toBe(`?year=${lastYear}&q=seeblick`);
	const inYear = Array.from({ length: COUNT }, (_, i) => i).filter(
		(i) => i % 3 === 1 && when(i).getFullYear() === lastYear
	).length;
	await expect(rows(page)).toHaveCount(inYear);

	// Into a stop and out of it, a reload, and "Back" to the whole history.
	await rows(page).first().click();
	await expect(sheet(page, 'Tankstopp')).toContainText('Seeblick Tank');
	await page.keyboard.press('Escape');
	await expect(sheet(page, 'Tankstopp')).toHaveCount(0);
	expect(query(page)).toBe(`?year=${lastYear}&q=seeblick`);
	await page.goBack();
	await expect.poll(() => query(page)).toBe('');
	await expect(search(page)).toHaveValue('');
	await expect(rows(page)).toHaveCount(50);
	await page.goForward();
	await expect(rows(page)).toHaveCount(inYear);
	await rows(page).first().click();
	await expect(sheet(page, 'Tankstopp')).toBeVisible();
	await page.reload();
	await expect(sheet(page, 'Tankstopp')).toBeVisible();
	await expect(rows(page)).toHaveCount(inYear);
	await expect(search(page)).toHaveValue('seeblick');
	await page.keyboard.press('Escape');
	await expect(sheet(page, 'Tankstopp')).toHaveCount(0);
	expect(query(page)).toBe(`?year=${lastYear}&q=seeblick`);
	await place(page, 'Verlauf').click();
	await expect.poll(() => query(page)).toBe('');
	await expect(rows(page)).toHaveCount(50);

	// Nothing found, in plain words, with a way back.
	await search(page).fill('gibt es nicht');
	await expect(page.getByRole('heading', { name: 'Kein Tankstopp gefunden' })).toBeVisible();
	await expect(page.getByText(/^Zu „gibt es nicht“ gibt es keinen Tankstopp/)).toBeVisible();
	await expect(search(page)).toBeFocused();
	await checkPage(page);
	await button(page, 'Alle Tankstopps zeigen').click();
	await expect(rows(page)).toHaveCount(50);
	await expect(search(page)).toHaveValue('');

	// A slow answer to an older search never replaces the one of the newer.
	let release = () => {};
	const held = new Promise<void>((done) => (release = done));
	await page.route(/history\?q=tankhof&kind=all$/, async (route) => {
		await held;
		await route.continue();
	});
	const slow = page.waitForRequest(/history\?q=tankhof&kind=all$/);
	await search(page).fill('tankhof');
	await slow;
	await search(page).fill('ferien');
	await expect(rows(page)).toHaveCount(1);
	const late = page.waitForResponse(/history\?q=tankhof&kind=all$/);
	release();
	await late;
	await expect(rows(page)).toHaveCount(1);
	// Escape empties the field first.
	await search(page).focus();
	await page.keyboard.press('Escape');
	await expect(search(page)).toHaveValue('');
	await expect(rows(page)).toHaveCount(50);

	// Below the line the filter is still on, and the page says so.
	await search(page).fill('ferien');
	await expect(rows(page)).toHaveCount(1);
	await page.setViewportSize(BELOW);
	await expect(page.getByText('Nur: „ferien“', { exact: true })).toBeVisible();
	await expect(page.getByRole('main').locator('a[href^="/history/"]')).toHaveCount(1);
	await checkPage(page);
	await page.setViewportSize(WIDE);
	await expect(rows(page)).toHaveCount(1);
	await button(page, 'Suche leeren').click();
	await expect(rows(page)).toHaveCount(50);

	// Without a connection: what the device has, and why it is not what was searched.
	await page.route('**/api/v1/**', (route) => route.abort());
	await search(page).fill('seeblick');
	await expect(
		page.getByText(/^Suchen und nach Jahr filtern braucht eine Verbindung/)
	).toBeVisible();
	await expect(rows(page)).toHaveCount(50);
	await checkPage(page);
	await page.unroute('**/api/v1/**');
	await button(page, 'Erneut versuchen').click();
	await expect(rows(page)).toHaveCount(20);
});

test('a new stop over two different pages: Tab, Enter, the station, the draft, the page behind it', async ({
	page
}) => {
	test.setTimeout(150_000);
	await signIn(page, newUsername, newPassword);
	const add = sheet(page, 'Neuer Tankstopp');
	const total = async () => (await call(page, 'GET', '/vehicles')).json.length;
	expect(await total()).toBe(2);

	// Over the table, only with the keyboard.
	await place(page, 'Verlauf').click();
	await expect(rows(page)).toHaveCount(50);
	await place(page, 'Tankstopp erfassen').focus();
	await page.keyboard.press('Enter');
	await expect(add).toBeVisible();
	await expect(add).toContainText('Kombi · Diesel');
	await expect(rows(page)).toHaveCount(50);
	await expect(field(page, 'Liter')).toBeFocused();
	await expect(footer(page)).not.toContainText('Verbrauch');
	await checkPage(page);
	await page.keyboard.type('30');
	await page.keyboard.press('Tab');
	await expect(field(page, 'Bezahlter Preis')).toBeFocused();
	await page.keyboard.type('60');
	// Something is missing: Enter says what, and leads there.
	await page.keyboard.press('Enter');
	await expect(field(page, 'Kilometerstand')).toBeFocused();
	await expect(add.getByText('Bitte ausfüllen.', { exact: true })).toBeVisible();
	await page.keyboard.type(String(10_000 + COUNT * 500));
	await expect(footer(page)).toContainText(/Verbrauch\s*6\.0\s*L\/100 km/);
	await page.keyboard.press('Tab');
	const station = field(page, 'Tankstelle');
	await expect(station).toBeFocused();
	const options = page.getByRole('listbox').getByRole('option');
	await expect(options).toHaveCount(3);
	// The list lies over the fields below and pushes nothing away.
	const switchAt = () =>
		add
			.getByRole('switch', { name: 'Voll getankt' })
			.evaluate((e) => e.getBoundingClientRect().top);
	const open = await switchAt();
	await checkPage(page);
	// In the list Enter takes the marked station; the next one saves.
	await page.keyboard.press('ArrowDown');
	const first = (await options.first().locator('.name').textContent()) ?? '';
	await page.keyboard.press('Enter');
	await expect(station).toHaveValue(first);
	await expect(add).toBeVisible();
	expect(Math.abs((await switchAt()) - open)).toBeLessThan(30);
	for (const name of ['Voll getankt', 'Rabatt (Coupon)']) {
		await page.keyboard.press('Tab');
		await expect(add.getByRole('switch', { name, exact: true })).toBeFocused();
	}
	await page.keyboard.press('Tab');
	await expect(field(page, 'Datum und Uhrzeit')).toBeFocused();
	await add.getByRole('switch', { name: 'Voll getankt' }).focus();
	await page.keyboard.press('Enter');
	await expect(add).toHaveCount(0);
	await expect(message(page)).toContainText(/Gespeichert: 60\.00 CHF\. 6\.0 L/);
	await expect(page).toHaveURL(/\/history$/);
	await expect(page.locator('tr.stop').first()).toContainText('60.00');
	await expect(place(page, 'Tankstopp erfassen')).toBeFocused();

	// Over the dashboard, which shows it; what is typed comes back after "Back", a link and a reload.
	await place(page, 'Übersicht').click();
	await place(page, 'Tankstopp erfassen').click();
	await field(page, 'Liter').fill('33');
	await page.goBack();
	await expect(add).toHaveCount(0);
	await expectHome(page);
	await expect(message(page)).toContainText('Deine Eingaben bleiben auf diesem Gerät');
	await place(page, 'Tankstopp erfassen').click();
	await expect(field(page, 'Liter')).toHaveValue('33');
	await place(page, 'Kosten').click();
	await expect(pageTitle(page, 'Kosten')).toBeVisible();
	await expect(add).toHaveCount(0);
	await place(page, 'Tankstopp erfassen').click();
	await expect(field(page, 'Liter')).toHaveValue('33');
	await page.reload();
	await expect(pageTitle(page, 'Kosten')).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('33');
	// Another vehicle: what is typed goes along.
	await useVehicle(page, 'Roller');
	await expect(add).toContainText('Roller · Benzin');
	await expect(field(page, 'Liter')).toHaveValue('33');
	await useVehicle(page, 'Kombi');
	await page.keyboard.press('Escape');
	const discard = question(page, 'Eingaben verwerfen?');
	await expect(discard).toBeVisible();
	await discard.getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expect(add).toHaveCount(0);
	await expect(pageTitle(page, 'Kosten')).toBeVisible();

	// Its address: over the dashboard, and closing it stays there.
	await page.goto('/add');
	await expect(add).toBeVisible();
	await expect(pageTitle(page, 'Übersicht')).toBeVisible();
	await field(page, 'Liter').fill('34');
	await field(page, 'Bezahlter Preis').fill('68');
	await field(page, 'Kilometerstand').fill(String(10_000 + (COUNT + 1) * 500));
	// Across the line and back: the same form, as a sheet from below.
	await page.setViewportSize(BELOW);
	await expect(field(page, 'Liter')).toHaveValue('34');
	await checkPage(page);
	await page.setViewportSize(NARROW);
	// The styles change at once, the page's parts a moment later (Safari's engine).
	await expect(page.locator('nav.glass .fold')).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('34');
	await expectNoOverflow(page, 'the new stop at 1100');
	await checkPage(page);
	await field(page, 'Kilometerstand').press('Enter');
	await expect(add).toHaveCount(0);
	await expectHome(page);
	await expect(page.getByRole('main')).toContainText('68.00');
});

test('long names, large amounts and other currencies: at 1100 px and with large text', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	const coach = await call(page, 'POST', '/vehicles', {
		name: 'Reisecar',
		vehicle_kind: 'truck',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	const long = 'Autobahnraststätte Hinterberg Süd (Fahrtrichtung Oberfeld), Zufahrt nur für Busse';
	for (const [day, km, more] of [
		['01', '1282362', {}],
		['09', '1284312', { station_name: long, volume_l: '612.4', pump_total: '12184.38' }],
		['18', '1286262', { station_name: long, currency: 'EUR', fx_rate: '0.94' }]
	] as const)
		expect(
			(
				await call(page, 'POST', `/vehicles/${coach.json.id}/fuel-stops`, {
					occurred_at: `2026-03-${day}T08:00:00+01:00`,
					odometer_km: km,
					volume_l: '600',
					price_entry: 'total',
					pump_total: '1135.70',
					...more
				})
			).status
		).toBe(201);
	await call(page, 'PATCH', '/me', { default_vehicle_id: coach.json.id });
	await page.setViewportSize(NARROW);
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(3);
	expect(await heads(page)).toHaveLength(7);
	// The amount in the vehicle's currency, and the stop's own as a label.
	await expect(page.locator('tr.stop').first()).toContainText(/EUR.*1['’]067\.56\s*CHF/s);
	const whole = async (what: string) => {
		await expectNoOverflow(page, what);
		// Only the station is cut.
		const cut = await page
			.locator('tr.stop :is(th, td:not(.station))')
			.evaluateAll(
				(cells) => cells.filter((cell) => cell.scrollWidth > cell.clientWidth + 1).length
			);
		expect(cut, what).toBe(0);
		const table = await page
			.locator('table')
			.evaluate((t) => t.scrollWidth - (t.parentElement?.clientWidth ?? 0));
		expect(table, what).toBeLessThanOrEqual(0);
		await checkPage(page);
	};
	await whole('the table at 1100');
	await rows(page).nth(1).click();
	await expect(sheet(page, 'Tankstopp')).toContainText(long);
	// Too narrow for the station: the sheet names it.
	await expect.poll(() => heads(page)).toEqual(['Tag', 'Liter', 'Verbrauch', 'Bezahlt']);
	await whole('the table beside the sheet at 1100');
	// Closed, or in a wider window, it is back, and never narrower than one can read.
	for (const width of [1280, 1360, 1440, 1600]) {
		await page.setViewportSize({ width, height: 860 });
		await expect
			.poll(
				() =>
					page
						.locator('thead th.station')
						.evaluateAll((cells) =>
							cells.every((cell) => cell.getBoundingClientRect().width >= 111)
						),
				`the station beside the sheet at ${width}`
			)
			.toBe(true);
	}
	await expect.poll(() => heads(page)).toContain('Tankstelle');
	await page.setViewportSize(NARROW);
	await expect.poll(() => heads(page)).not.toContain('Tankstelle');
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '125%';
	});
	// No column can leave any more: the table scrolls sideways in its card, the page does not.
	expect(
		await page.evaluate(
			() => document.documentElement.scrollWidth - document.documentElement.clientWidth
		)
	).toBe(0);
	await expect(page.locator('tr.stop .paid').nth(1)).toContainText(/12['’]184\.38/);
	await checkPage(page);
});

test('the columns: chosen in the account, as wide as this device wants them, and back to the standard', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await expectHome(page);
	await place(page, 'Verlauf').click();
	const standard = ['Tag', 'Tankstelle', 'Liter', 'Literpreis', 'km-Stand', 'Verbrauch', 'Bezahlt'];
	await expect.poll(() => heads(page)).toEqual(standard);

	// The switches count at once, and the table beside the sheet shows it.
	await button(page, 'Spalten').click();
	const choice = sheet(page, 'Spalten');
	const column = (name: string) => choice.getByRole('switch', { name, exact: true });
	await expect(column('Literpreis')).toBeChecked();
	await expect(column('Notiz')).not.toBeChecked();
	await column('Notiz').check();
	await column('Säulenpreis').check();
	await column('Literpreis').uncheck();
	const mine = [
		'Tag',
		'Tankstelle',
		'Liter',
		'Säulenpreis',
		'km-Stand',
		'Verbrauch',
		'Notiz',
		'Bezahlt'
	];
	// Beside the sheet there is no room for all of them: they stay, and the table scrolls.
	await expect.poll(() => heads(page)).toEqual(mine);
	await expectNoOverflow(page, 'chosen columns beside the sheet');
	await checkPage(page);
	await page.keyboard.press('Escape');
	await expect(choice).toHaveCount(0);
	await expect(button(page, 'Spalten')).toBeFocused();
	const saved = async () => (await call(page, 'GET', '/me')).json.history_columns;
	await expect
		.poll(saved)
		.toEqual(['station', 'litres', 'pump_price', 'odometer', 'consumption', 'note', 'paid']);
	await page.reload();
	await expect.poll(() => heads(page)).toEqual(mine);

	// Dragged to the left the litres get wider, by what the pointer went; the station gives the room.
	const width = async (name: string) => {
		const box = await page.getByRole('columnheader', { name, exact: true }).boundingBox();
		return Math.round(box?.width ?? 0);
	};
	const [litres, station] = [await width('Liter'), await width('Tankstelle')];
	const line = await edge(page, 'Liter').boundingBox();
	if (!line) throw new Error('no line beside the litres');
	const [x, y] = [line.x + line.width / 2, line.y + line.height / 2];
	await page.mouse.move(x, y);
	await page.mouse.down();
	await page.mouse.move(x - 60, y, { steps: 4 });
	await page.mouse.up();
	expect(Math.abs((await width('Liter')) - litres - 60)).toBeLessThanOrEqual(2);
	expect(Math.abs(station - (await width('Tankstelle')) - 60)).toBeLessThanOrEqual(2);
	await page.reload();
	await expect.poll(() => width('Liter')).toBeGreaterThan(litres + 50);
	// With the keys, never less than the numbers need; Home gives back the standard.
	await edge(page, 'Liter').focus();
	await page.keyboard.press('ArrowLeft');
	await expect.poll(() => width('Liter')).toBeGreaterThan(litres + 60);
	for (let i = 0; i < 6; i += 1) await page.keyboard.press('Shift+ArrowRight');
	await expect.poll(() => width('Liter')).toBe(litres);
	await page.keyboard.press('ArrowLeft');
	await page.keyboard.press('Home');
	await expect.poll(() => width('Liter')).toBe(litres);
	await expect(edge(page, 'Liter')).toBeFocused();
	await edge(page, 'Notiz').focus();
	await page.keyboard.press('Shift+ArrowLeft');
	await checkPage(page);

	await button(page, 'Spalten').click();
	await choice.getByRole('button', { name: 'Zurück zum Standard', exact: true }).click();
	await expect(column('Literpreis')).toBeChecked();
	await page.keyboard.press('Escape');
	await expect.poll(() => heads(page)).toEqual(standard);
	await expect.poll(saved).toBeNull();
	expect(await page.evaluate(() => localStorage.getItem('gefuel-columns'))).toBeNull();
});
