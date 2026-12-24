import type { Page } from '@playwright/test';
import { checkPage, expect, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep } from './totp-flow.ts';

/**
 * The question whether a stop was forgotten, for whoever uses no trip meter. When it is asked is in
 * src/lib/stops/gap.test.ts. A file of its own: the server allows 300 requests a minute for a sign-in, and
 * add-stop.spec.ts comes close to that on a fast machine.
 */

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page.getByLabel(name, { exact: true }).and(page.locator('input:not([type=radio])'));
const save = (page: Page) => page.locator('.footer button[type=submit]');
const message = (page: Page) => page.locator('.messages');

async function call(page: Page, method: string, path: string, body?: unknown) {
	const response = await page.request.fetch(`/api/v1${path}`, {
		method,
		data: body,
		headers: { origin: new URL(page.url()).origin }
	});
	expect(response.ok(), `${method} ${path}: ${response.status()}`).toBe(true);
	return response.json();
}

test('a stop that was not logged: one question in the form, and a quiet line on the page of the stop', async ({
	page
}) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, 'Überspringen').click();
	await expectHome(page);
	const body = { name: 'Oldtimer', fuel_type: 'petrol', currency: 'CHF' };
	const vehicle = (await call(page, 'POST', '/vehicles', body)).id;
	const stops = async () => (await call(page, 'GET', `/vehicles/${vehicle}/fuel-stops`)).stops;
	const log = (days: number, km: number, litres: string) =>
		call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
			occurred_at: new Date(Date.now() - days * 86_400_000).toISOString(),
			odometer_km: String(km),
			volume_l: litres,
			price_entry: 'total',
			pump_total: '80.00'
		});
	// 7.0 L/100 km, five times. Then 1600 km with one tank.
	for (let n = 0; n <= 5; n += 1) await log(70 - n * 10, 10_000 + n * 600, '42');
	await page.goto('/add');
	await field(page, 'Liter').fill('44');
	await field(page, 'Bezahlter Preis').fill('80');
	await field(page, 'Kilometerstand').fill('14600');
	await field(page, 'Kilometerstand').blur();
	const question = page.getByText(
		/^Das ergibt nur 2[.,]8 statt .* 7[.,]0 L\/100 km\.\s+Fehlt ein Tankstopp\?$/
	);
	const yes = button(page, 'Ja, davor fehlt ein Tankstopp');
	await expect(question).toBeVisible();
	await expect(page.locator('.warning')).toHaveCount(1);
	await expect(page.getByText(/ungewöhnlich viel/)).toHaveCount(0);
	await checkPage(page);

	await yes.click();
	await expect(page.getByText(/^Vermerkt: Davor fehlt ein Tankstopp/)).toBeVisible();
	await expect(page.locator('.warning')).toHaveCount(0);
	await button(page, 'Rückgängig').click();
	await expect(question).toBeVisible();

	// As far as this it is asked once more before saving, like before.
	await save(page).click();
	await expect(save(page)).toHaveText('Trotzdem speichern');
	await save(page).click();
	await expectHome(page);
	await expect(message(page).getByText(/^Gespeichert/)).toBeVisible();

	const [stored] = await stops();
	await page.goto(`/history/${stored.id}`);
	await expect(question).toBeVisible();
	await yes.click();
	await expect(question).toHaveCount(0);
	await expect(page.getByText('Nicht erfasst', { exact: true })).toBeVisible();
	expect((await stops())[0].missed_previous).toBe(true);
	await message(page).getByRole('button', { name: 'Rückgängig', exact: true }).click();
	await expect(question).toBeVisible();
	expect((await stops())[0].missed_previous).toBe(false);
	await checkPage(page);
});
