import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, newDevice, test } from './fixtures.ts';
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
 * Several stops at once in the desktop's table: ticking them, the bar, and one test per outcome of an action. What the server
 * does with a batch is tested against the API (backend/crates/gefuel/tests/history.rs), counting and wording in
 * src/lib/history/selection.test.ts. The tests run in this order on one fresh database.
 */

/** The field in the form: a column of the table has the same name. */
const litres = (page: Page) => page.getByRole('textbox', { name: 'Liter', exact: true });
const WIDE = { width: 1440, height: 900 };
test.use({ viewport: WIDE });

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
/** The rows: the link in the first cell is the row for the keyboard. */
const rows = (page: Page) => page.locator('table a[data-stop]');
const box = (page: Page, i: number) => page.locator('tr.stop').nth(i).getByRole('checkbox');
const head = (page: Page) =>
	page.getByRole('checkbox', { name: 'Alle geladenen Tankstopps auswählen' });
const bar = (page: Page) => page.locator('.bar.glass');
const inBar = (page: Page, name: string) =>
	page.getByRole('toolbar', { name: 'Auswahl' }).getByRole('button', { name });
const sheet = (page: Page, name: string) => page.getByRole('dialog', { name, exact: true });
const message = (page: Page) => page.locator('.messages').getByRole('status').first();
const report = (page: Page) => page.locator('.messages').getByRole('alert');
const inReport = (page: Page, name: string) => report(page).getByRole('button', { name });
const idOf = async (page: Page, i: number) =>
	(await rows(page).nth(i).getAttribute('data-stop')) ?? '';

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
const COUNT = 12;
/** The day of the row `i`: one stop every ten days, the newest ten days ago. */
const when = (i: number, hours = 0) =>
	new Date(Date.now() - (i + 1) * 10 * DAY + hours * 3_600_000).toISOString();
const km = (i: number) => 20_000 - i * 500;
const NAMES = ['Tankhof Lindenau', 'Seeblick Tank', 'Autohof Grenzblick'];

let kombi = '';
const paths = { stops: '' };

const log = (page: Page, vehicle: string, i: number, more: object = {}) =>
	call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: when(i),
		odometer_km: String(km(i)),
		volume_l: '30',
		price_entry: 'total',
		pump_total: '60.00',
		station_name: NAMES[i % 3],
		...more
	});

/** What somebody else does meanwhile: another request, of which this page knows nothing. */
async function editElsewhere(page: Page, id: string, note: string): Promise<void> {
	const { json: now } = await call(page, 'GET', `${paths.stops}/${id}`);
	const kept = Object.fromEntries(
		[
			'version',
			'occurred_at',
			'odometer_km',
			'is_full',
			'missed_previous',
			'volume_l',
			'price_entry',
			'pump_total',
			'paid_entry',
			'currency',
			'station_name'
		].map((key) => [key, now[key]])
	);
	const saved = await call(page, 'PUT', `${paths.stops}/${id}`, { ...kept, note });
	expect(saved.status, JSON.stringify(saved.json)).toBe(200);
}

async function openHistory(page: Page, count = COUNT): Promise<void> {
	await signIn(page, newUsername, newPassword);
	// After a failed test a new process goes on, which knows nothing of the ones before.
	const { json: vehicles } = await call(page, 'GET', '/vehicles');
	kombi = vehicles.find((vehicle: { name: string }) => vehicle.name === 'Kombi').id;
	paths.stops = `/vehicles/${kombi}/fuel-stops`;
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(count);
}

test('only the keyboard: tick, a range, the bar, delete, undo, and Escape', async ({ page }) => {
	test.setTimeout(150_000);
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	kombi = made.json.id;
	paths.stops = `/vehicles/${kombi}/fuel-stops`;
	for (let i = COUNT - 1; i >= 0; i -= 1) {
		const more = i === 1 ? { currency: 'EUR', fx_rate: '0.9' } : {};
		expect((await log(page, kombi, i, more)).status).toBe(201);
	}
	await call(page, 'POST', '/vehicles', { name: 'Roller', fuel_type: 'petrol', currency: 'CHF' });
	await call(page, 'PATCH', '/me', { default_vehicle_id: kombi });
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(COUNT);
	await checkPage(page);

	await rows(page).first().focus();
	await page.keyboard.press('Space');
	await expect(bar(page)).toContainText('1 ausgewählt');
	await expect(bar(page)).toContainText('30.00 L · 60.00 CHF');
	await expect(rows(page).first()).toHaveAccessibleName(/, ausgewählt$/);
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('ArrowDown');
	await page.keyboard.press('Shift+Space');
	await expect(bar(page)).toContainText('3 ausgewählt');
	await expect(bar(page)).toContainText('90.00 L · 174.00 CHF · EUR umgerechnet');
	for (const i of [0, 1, 2]) await expect(box(page, i)).toBeChecked();
	await expect(head(page)).toHaveJSProperty('indeterminate', true);
	await checkPage(page);

	// A stop opens and closes; the selection stays, also in a narrower window and after loading again.
	await page.keyboard.press('Enter');
	await expect(sheet(page, 'Tankstopp')).toBeVisible();
	await expectNoOverflow(page, 'the bar beside the sheet');
	await page.keyboard.press('Escape');
	await expect(sheet(page, 'Tankstopp')).toHaveCount(0);
	await expect(bar(page)).toContainText('3 ausgewählt');
	await page.setViewportSize({ width: 1099, height: 860 });
	await expect(page.locator('table')).toHaveCount(0);
	await expect(button(page, 'Fertig')).toBeVisible();
	await expect(bar(page)).toContainText('3 ausgewählt');
	await page.setViewportSize(WIDE);
	await expect(rows(page)).toHaveCount(COUNT);
	await expect(bar(page)).toContainText('3 ausgewählt');
	// The phone's mode was a step in the browser's history; none is left over.
	expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain('selecting');

	// One tab stop for the bar, the arrows inside.
	await rows(page).nth(2).focus();
	await page.keyboard.press('Tab');
	await expect(inBar(page, 'Tankstelle setzen (3)')).toBeFocused();
	await page.keyboard.press('ArrowLeft');
	await expect(inBar(page, 'Auswahl beenden')).toBeFocused();
	await page.keyboard.press('ArrowLeft');
	await expect(inBar(page, 'Löschen (3)')).toBeFocused();
	await page.keyboard.press('Enter');
	// The newest stops: nothing after them looks wrong, so nothing is asked.
	await expect(message(page)).toContainText('3 Tankstopps gelöscht.');
	await expect(rows(page)).toHaveCount(COUNT - 3);
	await expect(bar(page)).toHaveCount(0);
	await expect(page.locator('table a[data-stop]:focus')).toHaveCount(1);
	await message(page).getByRole('button', { name: 'Rückgängig' }).press('Enter');
	await expect(message(page)).toContainText('3 Tankstopps wiederhergestellt.');
	await expect(rows(page)).toHaveCount(COUNT);

	await rows(page).nth(4).focus();
	await page.keyboard.press('Space');
	await expect(bar(page)).toContainText('1 ausgewählt');
	await page.keyboard.press('Escape');
	await expect(bar(page)).toHaveCount(0);
	await expect(rows(page).nth(4)).toBeFocused();
});

test('the mouse: a range, all, another filter and another vehicle', async ({ page }) => {
	await openHistory(page);
	await box(page, 6).click();
	await box(page, 3).click({ modifiers: ['Shift'] });
	await expect(bar(page)).toContainText('4 ausgewählt');
	await expect(sheet(page, 'Tankstopp')).toHaveCount(0);
	await box(page, 5).click();
	await expect(bar(page)).toContainText('3 ausgewählt');
	await head(page).click();
	await expect(bar(page)).toContainText(`${COUNT} ausgewählt`);
	await expect(head(page)).toBeChecked();
	await head(page).click();
	await expect(bar(page)).toHaveCount(0);

	await box(page, 0).click();
	await page.getByRole('searchbox').fill('seeblick');
	await expect(rows(page)).toHaveCount(COUNT / 3);
	await expect(bar(page)).toHaveCount(0);
	await box(page, 0).click();
	await expect(bar(page)).toContainText('1 ausgewählt');
	await useVehicle(page, 'Roller');
	await expect(bar(page)).toHaveCount(0);
	await useVehicle(page, 'Kombi');
	await expect(rows(page).first()).toBeVisible();
	await expect(bar(page)).toHaveCount(0);
});

test('the question about the consumption: once, with a way back, with and without marks', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/\/fuel-stops\/batch$/);
	await openHistory(page);
	const asked = sheet(page, 'Waren das echte Tankstopps?');
	// Two places.
	for (const i of [3, 6, 7]) await box(page, i).click();
	await inBar(page, 'Löschen (3)').click();
	await expect(asked).toBeVisible();
	await checkPage(page);
	await page.keyboard.press('Escape');
	await expect(asked).toBeHidden();
	await expect(rows(page)).toHaveCount(COUNT);
	await expect(inBar(page, 'Löschen (3)')).toBeFocused();
	await page.keyboard.press('Enter');
	await expect(asked).toBeVisible();
	await page.goBack();
	await expect(asked).toBeHidden();
	await expect(bar(page)).toContainText('3 ausgewählt');
	await expect(page).toHaveURL(/\/history$/);

	await inBar(page, 'Löschen (3)').click();
	await button(page, 'Ja, löschen und Strecken auslassen').click();
	await expect(message(page)).toContainText('3 Tankstopps gelöscht.');
	await expect(rows(page)).toHaveCount(COUNT - 3);
	const missing = page.locator('tr.stop').filter({ hasNotText: 'L/100 km' });
	// The two after the gaps, and the first stop of all.
	await expect(missing).toHaveCount(3);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(rows(page)).toHaveCount(COUNT);
	await expect(missing).toHaveCount(1);

	for (const i of [3, 6]) await box(page, i).click();
	await inBar(page, 'Löschen (2)').click();
	await button(page, 'Nein, nur löschen').click();
	await expect(rows(page)).toHaveCount(COUNT - 2);
	await expect(missing).toHaveCount(1);
	await expect(page.locator('tr.stop').filter({ hasText: '3.0 L/100 km' })).toHaveCount(2);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(rows(page)).toHaveCount(COUNT);
});

test('skipped: changed or deleted by someone else, then deleted anyway, and undone together', async ({
	page
}) => {
	await openHistory(page);
	const [first, second, third] = [await idOf(page, 0), await idOf(page, 1), await idOf(page, 2)];
	for (const i of [0, 1, 2]) await box(page, i).click();
	await editElsewhere(page, second, 'inzwischen');
	expect((await call(page, 'DELETE', `${paths.stops}/${third}`)).status).toBe(204);
	await inBar(page, 'Löschen (3)').click();
	await expect(report(page)).toContainText('1 von 3 Tankstopps gelöscht');
	await expect(report(page).getByRole('heading', { level: 3 })).toHaveText([
		'1 gelöscht',
		'1 übersprungen',
		'1 übersprungen'
	]);
	await expect(report(page)).toContainText('wurde geändert, nachdem du ihn ausgewählt hast');
	await expect(report(page)).toContainText('schon gelöscht oder nicht mehr da');
	// What changed is still there and still selected; what is gone is not.
	await expect(bar(page)).toContainText('1 ausgewählt');
	await expect(rows(page)).toHaveCount(COUNT - 2);
	await expect(box(page, 0)).toBeChecked();
	await checkPage(page);
	const places = await page.evaluate(() => {
		const at = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
		return at('.report').bottom - at('.bar.glass').top;
	});
	expect(places, 'the report stands above the bar').toBeLessThan(0);

	await inReport(page, 'Trotzdem löschen (1)').click();
	await expect(message(page)).toContainText('2 Tankstopps gelöscht.');
	await expect(report(page)).toHaveCount(0);
	await expect(rows(page)).toHaveCount(COUNT - 3);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('2 Tankstopps wiederhergestellt.');
	await expect(page.locator(`a[data-stop="${first}"]`)).toBeVisible();
	expect((await call(page, 'POST', `${paths.stops}/${third}/restore`)).status).toBe(200);
});

test('refused: a stop that no longer fits stays deleted, the others come back', async ({
	page
}) => {
	await openHistory(page);
	await box(page, 0).click();
	await box(page, 1).click();
	await inBar(page, 'Löschen (2)').click();
	await expect(rows(page)).toHaveCount(COUNT - 2);
	// Logged meanwhile between the two, with more kilometres than the newer one.
	const between = await log(page, kombi, 0, {
		occurred_at: when(1, 24),
		odometer_km: String(km(0) + 50)
	});
	expect(between.status).toBe(201);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(report(page)).toContainText('1 von 2 Tankstopps wiederhergestellt');
	await expect(report(page).getByRole('heading', { level: 3 })).toHaveText([
		'1 wiederhergestellt',
		'1 abgelehnt'
	]);
	await expect(report(page)).toContainText(/20.000 km\) passt nicht mehr.*Er bleibt gelöscht\./);
	await expect(rows(page)).toHaveCount(COUNT);
	await checkPage(page);
	await inReport(page, 'Schließen').press('Enter');
	await expect(report(page)).toHaveCount(0);
	await expect(page.locator('table a[data-stop]:focus')).toHaveCount(1);
});

test('no answer: the report says what is not known, and the next try can still be undone', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/\/fuel-stops\/batch$/);
	await openHistory(page);
	await box(page, 0).click();
	// It arrives, and the answer is lost.
	await page.route(
		'**/fuel-stops/batch',
		async (route) => {
			await route.fetch();
			await route.abort();
		},
		{ times: 1 }
	);
	await inBar(page, 'Löschen (1)').click();
	await expect(report(page)).toContainText('Der Server hat nicht geantwortet');
	await expect(report(page)).toContainText('1 unklar');
	await expect(rows(page)).toHaveCount(COUNT - 1);
	await expect(bar(page)).toContainText('1 ausgewählt');
	await inBar(page, 'Löschen (1)').click();
	await expect(message(page)).toContainText('1 Tankstopp gelöscht.');
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(rows(page)).toHaveCount(COUNT);
});

test('the station for several stops, also over an open form with unsaved input', async ({
	page
}) => {
	await openHistory(page);
	const changed = await idOf(page, 2);
	for (const i of [0, 1, 2]) await box(page, i).click();
	await rows(page).nth(1).click();
	await button(page, 'Bearbeiten').click();
	await litres(page).fill('31');
	await inBar(page, 'Tankstelle setzen (3)').click();
	const discard = sheet(page, 'Änderungen verwerfen?');
	await discard.getByRole('button', { name: 'Verwerfen', exact: true }).click();
	const set = sheet(page, 'Tankstelle setzen');
	await expect(set).toContainText('Name und Ort der Tankstelle werden bei allen 3');
	await checkPage(page);
	await set.getByRole('button', { name: 'Bei 3 Tankstopps setzen' }).click();
	await expect(set.getByText('Bitte ausfüllen.', { exact: true })).toBeVisible();
	const field = set.getByRole('combobox', { name: 'Tankstelle' });
	await expect(field).toBeFocused();
	await expect(set.getByRole('option')).toHaveCount(3);
	await field.fill('Neue Tanke');
	await editElsewhere(page, changed, 'noch einmal');
	await field.press('Enter');
	await expect(report(page)).toContainText('Tankstelle bei 2 von 3 Tankstopps gesetzt');
	await expect(sheet(page, 'Tankstopp')).toContainText('Neue Tanke');
	await inReport(page, 'Trotzdem setzen (1)').click();
	await expect(message(page)).toContainText('Tankstelle bei 3 Tankstopps gesetzt.');
	await expect(page.locator('tr.stop').filter({ hasText: 'Neue Tanke' })).toHaveCount(3);
	await expect(bar(page)).toHaveCount(0);
});

test('the open stop is deleted along: its form asks first, then the sheet closes', async ({
	page
}) => {
	await openHistory(page);
	await box(page, 0).click();
	await box(page, 1).click();
	await rows(page).nth(1).click();
	await button(page, 'Bearbeiten').click();
	await litres(page).fill('31');
	const discard = sheet(page, 'Änderungen verwerfen?');
	await inBar(page, 'Löschen (2)').click();
	await discard.getByRole('button', { name: 'Weiter bearbeiten', exact: true }).click();
	await expect(rows(page)).toHaveCount(COUNT);
	await expect(litres(page)).toHaveValue('31');
	await inBar(page, 'Löschen (2)').click();
	await discard.getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expect(message(page)).toContainText('2 Tankstopps gelöscht.');
	await expect(page.getByRole('dialog')).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
	await expect(rows(page)).toHaveCount(COUNT - 2);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(rows(page)).toHaveCount(COUNT);
});

test('CSV: of the selection, of what was found, of the whole vehicle', async ({ page }) => {
	await openHistory(page);
	const lines = async (start: () => Promise<void>) => {
		const download = page.waitForEvent('download');
		await start();
		const file = await download;
		expect(file.suggestedFilename()).toMatch(/^gefuel-kombi-.*\.csv$/);
		return (await readFile((await file.path()) as string, 'utf8')).trim().split('\n').length - 1;
	};
	const gone = await idOf(page, 0);
	await box(page, 0).click();
	await box(page, 2).click();
	expect(await lines(() => inBar(page, 'CSV (2)').click())).toBe(2);
	await expect(message(page)).toContainText('Gespeichert: gefuel-kombi');
	await expect(bar(page)).toContainText('2 ausgewählt');
	expect((await call(page, 'DELETE', `${paths.stops}/${gone}`)).status).toBe(204);
	expect(await lines(() => inBar(page, 'CSV (2)').click())).toBe(1);
	await expect(message(page)).toContainText('1 Tankstopp fehlt in der Datei');
	expect((await call(page, 'POST', `${paths.stops}/${gone}/restore`)).status).toBe(200);

	expect(await lines(() => button(page, 'CSV: alle Tankstopps exportieren').click())).toBe(COUNT);
	await page.getByRole('searchbox').fill('neue tanke');
	await expect(rows(page)).toHaveCount(3);
	expect(await lines(() => button(page, 'CSV: gefundene Tankstopps exportieren').click())).toBe(3);
});

test('read-only: only the export, and why; without a connection nothing can be ticked', async ({
	page,
	browser,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\//);
	await openHistory(page);
	const { json } = await call(page, 'POST', '/invitations', { note: null });
	const context = await newDevice(browser);
	const reader = await context.newPage();
	await reader.goto('/login');
	const account = await call(reader, 'POST', '/invitations/accept', {
		token: new URL(json.link).hash.slice(1),
		username: 'jonas',
		display_name: 'Jonas Example',
		password: 'a long sentence for jonas'
	});
	expect(account.status).toBe(200);
	const settings = {
		instance_name: 'E2E',
		default_language: 'de',
		default_currency: 'CHF',
		share_from_list: true
	};
	expect((await call(page, 'PUT', '/admin/instance', settings)).status).toBe(200);
	const body = { user_id: account.json.id, role: 'read_only' };
	const added = await call(page, 'POST', `/vehicles/${kombi}/members`, body);
	expect(added.status, JSON.stringify(added.json)).toBe(201);
	await reader.goto('/history');
	await expect(rows(reader)).toHaveCount(COUNT);
	await box(reader, 1).click();
	await expect(bar(reader)).toContainText('Nur lesen: Du kannst exportieren, aber nichts ändern.');
	await expect(reader.getByRole('toolbar').getByRole('button')).toHaveCount(2);
	await expect(inBar(reader, 'CSV (1)')).toBeVisible();
	await checkPage(reader);
	await context.close();

	await box(page, 0).click();
	await page.route('**/api/v1/**', (route) => route.abort());
	await inBar(page, 'Löschen (1)').click();
	await expect(bar(page)).toContainText('Keine Verbindung');
	await expect(page.getByRole('toolbar').getByRole('button')).toHaveCount(1);
	await expect(box(page, 1)).toBeDisabled();
	await expect(page.locator('#history-keys')).toContainText('Auswählen braucht eine Verbindung.');
	await checkPage(page);
	await page.unroute('**/api/v1/**');
	await button(page, 'Erneut versuchen').click();
	await expect(box(page, 1)).toBeEnabled();
	await expect(bar(page)).toContainText('1 ausgewählt');
});

test('more than 200: select all, one question, two parts, an interruption, and the undo', async ({
	page,
	guard
}) => {
	test.setTimeout(240_000);
	guard.allowFailedLoad(/\/fuel-stops\/batch$/);
	await signIn(page, newUsername, newPassword);
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Lieferwagen',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	const vehicle = made.json.id as string;
	const MANY = 212;
	for (let i = MANY - 1; i >= 0; i -= 1) {
		const added = await log(page, vehicle, i, {
			occurred_at: new Date(Date.now() - (i + 1) * DAY).toISOString(),
			odometer_km: String(200_000 - i * 500)
		});
		expect(added.status, JSON.stringify(added.json)).toBe(201);
	}
	await call(page, 'PATCH', '/me', { default_vehicle_id: vehicle });
	const left = async () =>
		(await call(page, 'GET', `/vehicles/${vehicle}/fuel-stops?limit=1`)).json.matching.stop_count;
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(50);
	await head(page).click();
	await expect(page.getByText('Alle 50 geladenen Tankstopps sind ausgewählt.')).toBeVisible();
	await checkPage(page);
	await button(page, `Alle ${MANY} Tankstopps auswählen`).click();
	await expect(page.getByText(`Alle ${MANY} Tankstopps sind ausgewählt.`)).toBeVisible();
	await expect(button(page, 'Auswahl aufheben')).toBeFocused();
	await expect(bar(page)).toContainText(`${MANY} ausgewählt`);
	// The newest and the oldest stay: a gap between them.
	await box(page, 0).click();
	await rows(page).nth(49).focus();
	for (let shown = 50; shown < MANY; shown += 50) {
		await page.keyboard.press('End');
		await page.keyboard.press('ArrowDown');
		await expect.poll(() => rows(page).count()).toBeGreaterThan(shown);
	}
	await expect(rows(page)).toHaveCount(MANY);
	await box(page, MANY - 1).click();
	await expect(bar(page)).toContainText(`${MANY - 2} ausgewählt`);

	// Asked before anything is deleted.
	const asked = sheet(page, 'Waren das echte Tankstopps?');
	await inBar(page, `Löschen (${MANY - 2})`).click();
	await expect(asked).toBeVisible();
	expect(await left()).toBe(MANY);
	// The first part is done; the second one is refused.
	let parts = 0;
	await page.route('**/fuel-stops/batch', (route) => {
		const { stops } = route.request().postDataJSON();
		if (stops.length === 200) return route.continue();
		parts += 1;
		return route.fulfill({
			status: 503,
			headers: { 'retry-after': '2' },
			contentType: 'application/problem+json',
			body: JSON.stringify({ code: 'busy' })
		});
	});
	await button(page, 'Ja, löschen und Strecken auslassen').click();
	await expect(report(page)).toContainText(`200 von ${MANY - 2} Tankstopps gelöscht`);
	await expect(report(page)).toContainText('10 nicht bearbeitet');
	expect(parts).toBe(1);
	expect(await left()).toBe(MANY - 200);
	await expect(bar(page)).toContainText('10 ausgewählt');
	await page.unroute('**/fuel-stops/batch');

	// Exactly these 200 come back, and the mark goes.
	await inReport(page, 'Rückgängig').click();
	await expect(message(page)).toContainText('200 Tankstopps wiederhergestellt.');
	expect(await left()).toBe(MANY);

	// All in one go, and back in two parts. The first page is there again before all of it is ticked.
	await expect(rows(page).nth(49)).toBeAttached();
	await head(page).click();
	await button(page, `Alle ${MANY} Tankstopps auswählen`).click();
	await expect(bar(page)).toContainText(`${MANY} ausgewählt`);
	await inBar(page, `Löschen (${MANY})`).click();
	await expect(message(page)).toContainText(`${MANY} Tankstopps gelöscht.`);
	expect(await left()).toBe(0);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText(`${MANY} Tankstopps wiederhergestellt.`);
	expect(await left()).toBe(MANY);
	await expect(page.locator('tr.stop').first()).toContainText('6.0 L/100 km');
});
