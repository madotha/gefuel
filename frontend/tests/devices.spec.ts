import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, newDevice, test } from './fixtures.ts';
import { freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/** "Your devices" in the settings. Which sessions the server ends, and whose, has its own API tests. */

const list = (page: Page) => page.locator('#devices');
const rows = (page: Page) => list(page).getByRole('listitem');

async function openSettings(page: Page): Promise<void> {
	await page.goto('/settings');
	await expect(list(page).getByText('Dieses Gerät', { exact: true })).toBeVisible();
}

test('other devices are seen and signed out, one or all', async ({ page, browser, guard }) => {
	await freshInstance(page);
	await openSettings(page);
	await expect(rows(page)).toHaveCount(1);
	const all = page.getByRole('button', { name: 'Alle anderen Geräte abmelden', exact: true });
	await expect(all).toHaveCount(0);

	const contexts = [await newDevice(browser), await newDevice(browser)];
	const [phone, tablet] = [await contexts[0].newPage(), await contexts[1].newPage()];
	for (const device of [phone, tablet]) await signedIn(device, newUsername, newPassword);

	await openSettings(page);
	await expect(rows(page)).toHaveCount(3);
	// The device in hand stands at the top.
	await expect(rows(page).first()).toContainText('Dieses Gerät');
	await expect(rows(page).nth(1)).toContainText('zuletzt benutzt');
	await expectNoOverflow(page, 'the list of devices');
	await checkPage(page);

	// The tablet was used last: it stands before the phone.
	await list(page)
		.getByRole('button', { name: /^Abmelden/ })
		.first()
		.click();
	await expect(page.getByText(/^Abgemeldet: /)).toBeVisible();
	await expect(rows(page)).toHaveCount(2);
	await tablet.goto('/');
	await expect(tablet.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();

	// All others: only after a question.
	await all.click();
	const sheet = page.getByRole('dialog', { name: 'Andere Geräte abmelden?' });
	await checkPage(page);
	await sheet.getByRole('button', { name: 'Abbrechen', exact: true }).click();
	await expect(sheet).toBeHidden();
	await phone.goto('/settings');
	await expect(rows(phone)).toHaveCount(2);
	await all.click();
	await sheet.getByRole('button', { name: 'Alle anderen abmelden', exact: true }).click();
	await expect(page.getByText('Alle anderen Geräte sind abgemeldet.')).toBeVisible();
	await expect(rows(page)).toHaveCount(1);
	await expect(all).toHaveCount(0);
	await phone.goto('/');
	await expect(phone.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	for (const context of contexts) await context.close();

	// Without a connection the list says so, and comes with the next try.
	guard.allowFailedLoad(/^\/api\/v1\/me\/sessions$/);
	await page.route('**/api/v1/me/sessions', (route) => route.abort());
	await page.reload();
	await expect(list(page).getByText(/^Keine Verbindung\. Deine Geräte/)).toBeVisible();
	await page.unroute('**/api/v1/me/sessions');
	await page.getByRole('button', { name: 'Erneut versuchen', exact: true }).click();
	await expect(rows(page)).toHaveCount(1);
});
