import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep } from './totp-flow.ts';

/**
 * The fields each user chooses, with the trip meters and the effective price, which are hidden until then: one way through the browser. Which field
 * may stand where is in src/lib/stops/fields.test.ts, what the comparison says in trips.test.ts, the
 * amounts are in form.test.ts.
 */

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page.getByLabel(name, { exact: true }).and(page.locator('input:not([type=radio]), textarea'));
const place = (page: Page, name: RegExp) => page.getByRole('dialog').getByRole('radio', { name });
const save = (page: Page) => page.locator('.footer button[type=submit]');
const row = (page: Page, label: string) =>
	page
		.getByRole('listitem')
		.filter({ has: page.getByText(label, { exact: true }) })
		.first();

async function call(page: Page, method: string, path: string, body?: unknown) {
	const response = await page.request.fetch(`/api/v1${path}`, {
		method,
		data: body,
		headers: { origin: new URL(page.url()).origin }
	});
	expect(response.ok(), `${method} ${path}: ${response.status()}`).toBe(true);
	return response.json();
}

const chosen = async (page: Page) => (await call(page, 'GET', '/me')).form_fields.fuel_stop;

async function fill(page: Page, km: string, trip: string) {
	await field(page, 'Liter').fill('38.4');
	await field(page, 'Bezahlter Preis').fill('72.90');
	await field(page, 'Kilometerstand').fill(km);
	await field(page, 'Trip A').fill(trip);
	// Questions belong to finished numbers.
	await field(page, 'Trip A').blur();
}

test('a user takes the trip meter into the form, and it is compared with the odometer', async ({
	page
}) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, 'Überspringen').click();
	await expectHome(page);
	const vehicle = (
		await call(page, 'POST', '/vehicles', { name: 'Kombi', fuel_type: 'diesel', currency: 'CHF' })
	).id;
	const week = new Date(Date.now() - 7 * 86_400_000).toISOString();
	const path = `/vehicles/${vehicle}/fuel-stops`;
	await call(page, 'POST', path, {
		occurred_at: week,
		odometer_km: '10000',
		volume_l: '40',
		price_entry: 'total',
		pump_total: '76'
	});

	// Nobody has chosen anything: no trip meter anywhere. The way to the setting is at the end of the form.
	await page.goto('/add');
	await field(page, 'Liter').fill('38.4');
	await page.locator('summary').click();
	await expect(field(page, 'Währung')).toBeVisible();
	await expect(page.getByLabel('Trip A')).toHaveCount(0);
	await page.getByRole('link', { name: 'Felder anpassen' }).click();
	await expect(
		page.getByRole('heading', { level: 1, name: 'Felder beim Tankstopp' })
	).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'the list of fields');

	// A choice counts at once; the sheet stays open until "Fertig".
	const tripRow = page.getByRole('button', { name: 'Trip A' });
	await expect(tripRow).toContainText('Ausgeblendet');
	await tripRow.click();
	await expect(place(page, /^Ausgeblendet/)).toBeChecked();
	await place(page, /^Unter/).check({ force: true });
	// With the keyboard like every group of radio buttons.
	await page.keyboard.press('ArrowUp');
	await expect(place(page, /^Im Formular/)).toBeChecked();
	await expect.poll(() => chosen(page)).toEqual({ trip_a: 'form' });
	await checkPage(page);
	await button(page, 'Fertig').click();
	await expect(page.getByRole('dialog', { name: 'Trip A' })).toHaveCount(0);
	await expect(tripRow).toContainText('Im Formular');
	await expect(tripRow).toBeFocused();

	const effectiveRow = page.getByRole('button', { name: 'Effektiver Preis' });
	await effectiveRow.click();
	// Saved, and closed before the page has read the account again: the list shows the new place all the same.
	let asked = () => {};
	const reading = new Promise<void>((done) => (asked = done));
	await page.route('**/api/v1/me', async (route) => {
		if (route.request().method() === 'GET') {
			asked();
			await new Promise((done) => setTimeout(done, 1500));
		}
		await route.continue().catch(() => undefined);
	});
	await place(page, /^Im Formular/).check({ force: true });
	await reading;
	await button(page, 'Fertig').click();
	await expect(page.getByRole('dialog', { name: 'Effektiver Preis' })).toHaveCount(0);
	// Long enough for that answer.
	await page.waitForTimeout(2000);
	await expect(effectiveRow).toContainText('Im Formular');
	await page.unroute('**/api/v1/me');
	expect(await chosen(page)).toEqual({ trip_a: 'form', effective: 'form' });

	// One that cannot be hidden says why.
	await page.getByRole('button', { name: 'Datum und Uhrzeit' }).click();
	await expect(place(page, /^Ausgeblendet/)).toHaveCount(0);
	await expect(page.getByText(/^Lässt sich nicht ausblenden/)).toBeVisible();
	await button(page, 'Fertig').click();
	await expect(page.getByRole('dialog', { name: 'Datum und Uhrzeit' })).toHaveCount(0);

	// Back in the form what was typed is still there, and now the trip meter too.
	if (isDesktop(page)) await page.goBack();
	else await button(page, 'Zurück').click();
	await expect(field(page, 'Liter')).toHaveValue('38.4');
	await expect(field(page, 'Effektiver Preis')).toBeVisible();
	await fill(page, '10662', '541.6');
	const question = page.getByText(/120[.,]4 km sind von Trip A nicht abgedeckt\.\s+Fehlt ein/);
	await expect(question).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'the form with a question');

	// One button sets the mark, the same one takes it back.
	const mark = page.getByRole('switch', { name: 'Davor fehlt ein Tankstopp' });
	await button(page, 'Ja, davor fehlt ein Tankstopp').click();
	await expect(question).toHaveCount(0);
	await expect(button(page, 'Rückgängig')).toBeFocused();
	if (!(await mark.isVisible())) await page.locator('summary').click();
	await expect(mark).toBeChecked();
	await button(page, 'Rückgängig').click();
	await expect(mark).not.toBeChecked();
	await expect(question).toBeVisible();

	await fill(page, '10662', '661,6');
	await expect(page.getByText(/^Trip und Kilometerstand passen \(0[.,]4 km/)).toBeVisible();

	// Both prices are after the discount; the till rounded up, which is nothing to ask about.
	await page.getByRole('switch', { name: 'Rabatt (Coupon)' }).click();
	await field(page, 'Effektiver Preis').fill('72.88');
	await expect(page.getByText(/^Rundung: \+0[.,]02 CHF$/)).toBeVisible();
	await save(page).click();
	await expect(page.locator('.messages').getByText(/^Gespeichert: 72[.,]90/)).toBeVisible();
	const [stop] = (await call(page, 'GET', path)).stops;
	expect(stop).toMatchObject({ trip_a_km: '661.6', trip_b_km: null, missed_previous: false });
	// 38.4 x 0.05 = 1.92 before the discount.
	expect(stop).toMatchObject({ pump_total: '74.80', paid_entry: 'typed', paid_total: '72.90' });

	await page.goto(`/history/${stop.id}`);
	await expect(row(page, 'Trip A')).toContainText(/661[.,]6 km/);
	await expect(row(page, 'Strecke laut Kilometerstand')).toContainText('662 km');
	await expect(row(page, 'Unterschied')).toContainText(/Passt\s*0[.,]4 km/);
	await expect(row(page, 'Preis an der Säule')).toContainText('74.80 CHF');
	await expect(row(page, 'Rabatt')).toContainText('1.92 CHF');
	await expect(row(page, 'Effektiver Preis')).toContainText('72.88 CHF');
	await expect(row(page, 'Rundung')).toContainText('+0.02 CHF');
	await expect(row(page, 'Bezahlter Preis')).toContainText('72.90 CHF');
	await checkPage(page);

	// Everything back: the value of the stored stop is still seen, and stays there while it is emptied.
	await page.goto('/settings/fields');
	await button(page, 'Zurück zum Standard').click();
	await expect(page.getByText('Alle Felder stehen wieder wie im Standard.')).toBeVisible();
	expect(await chosen(page)).toEqual({});
	await page.goto(`/history/${stop.id}`);
	await button(page, 'Bearbeiten').click();
	await expect(field(page, 'Trip A')).toHaveValue(/^661[.,]6$/);
	await expect(field(page, 'Effektiver Preis')).toHaveValue(/^72[.,]88$/);
	await field(page, 'Trip A').fill('');
	await expect(field(page, 'Trip A')).toBeVisible();
	await save(page).click();
	await expect(row(page, 'Kilometerstand')).toBeVisible();
	await expect(row(page, 'Trip A')).toHaveCount(0);
	expect((await call(page, 'GET', `${path}/${stop.id}`)).trip_a_km).toBeNull();
});
