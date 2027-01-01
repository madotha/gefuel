import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import { freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/** "Access for other programs" in the settings. What a key reaches, and when it ends, has its own API tests. */

const list = (page: Page) => page.locator('#access-keys');

/** As another program asks: without the cookies of the browser. */
async function widget(page: Page, key: string): Promise<{ status: number; json: unknown }> {
	const answer = await fetch(new URL('/api/v1/widget', page.url()), {
		headers: { authorization: `Bearer ${key}` }
	});
	return { status: answer.status, json: await answer.json() };
}

test('a key for a dashboard is made, works, and is revoked', async ({ page }) => {
	await freshInstance(page);
	const made = await page.request.post('/api/v1/vehicles', {
		headers: { origin: new URL(page.url()).origin },
		data: { name: 'Familienauto', fuel_type: 'petrol' }
	});
	expect(made.ok()).toBe(true);
	await page.goto('/settings');
	await expect(list(page).getByText('Noch kein Schlüssel')).toBeVisible();

	await page.getByRole('button', { name: 'Neuer Schlüssel', exact: true }).click();
	const sheet = page.getByRole('dialog', { name: 'Neuer Schlüssel' });
	await sheet.getByLabel('Name', { exact: true }).fill('Startseite');
	await expectNoOverflow(page, 'the form for a key');
	await checkPage(page);
	await sheet.getByRole('button', { name: 'Schlüssel erstellen', exact: true }).click();
	const shown = sheet.getByLabel('Schlüssel', { exact: true });
	await expect(shown).toHaveText(/^gfl_[0-9a-f]{8}_[\w-]{43}$/);
	const key = (await shown.textContent()) ?? '';
	// The entry for the dashboard names the instance, never the key.
	const entry = sheet.getByRole('region', { name: 'Für Homepage' });
	await expect(entry).toContainText('/api/v1/widget');
	await expect(entry).not.toContainText(key);
	await expectNoOverflow(page, 'the new key');
	await checkPage(page);
	const first = await widget(page, key);
	expect(first).toMatchObject({
		status: 200,
		json: { vehicle: 'Familienauto', last_litres: null }
	});

	// Shown once: closed, it is gone for good.
	await sheet.getByRole('button', { name: 'Fertig', exact: true }).click();
	await expect(sheet).toBeHidden();
	await expect(page.getByText(key)).toHaveCount(0);
	await expect(list(page)).toContainText('Dashboard · Familienauto · gültig bis');
	await expectNoOverflow(page, 'the list of keys');

	await list(page)
		.getByRole('button', { name: /Startseite/ })
		.click();
	const one = page.getByRole('dialog', { name: 'Startseite' });
	await expect(one).toContainText(key.slice(0, 12));
	await checkPage(page);
	await one.getByRole('button', { name: 'Widerrufen', exact: true }).click();
	const question = page.getByRole('dialog', { name: 'Schlüssel widerrufen?' });
	await question.getByRole('button', { name: 'Widerrufen', exact: true }).click();
	await expect(page.getByText('Widerrufen: Startseite')).toBeVisible();
	await expect(list(page).getByText('Noch kein Schlüssel')).toBeVisible();
	expect((await widget(page, key)).status).toBe(401);
});

test('a new password ends the keys, and the switch of the admin lets them rest', async ({
	page
}) => {
	await signedIn(page, newUsername, newPassword);
	await page.goto('/settings');
	await page.getByRole('button', { name: 'Neuer Schlüssel', exact: true }).click();
	const sheet = page.getByRole('dialog', { name: 'Neuer Schlüssel' });
	await sheet.getByRole('radio', { name: 'Alles lesen', exact: true }).check();
	await sheet.getByLabel('Name', { exact: true }).fill('Skript');
	await sheet.getByRole('button', { name: 'Schlüssel erstellen', exact: true }).click();
	await sheet.getByRole('button', { name: 'Fertig', exact: true }).click();
	await expect(list(page)).toContainText('Alles lesen · Alle Fahrzeuge');

	await page.goto('/admin/features');
	const access = page.getByRole('switch', { name: 'Zugriff für andere Programme' });
	await expect(page.getByText('Gültige Schlüssel zurzeit: 1.')).toBeVisible();
	await access.click();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await page.goto('/settings');
	await expect(list(page)).toContainText('Deine Schlüssel ruhen so lange.');
	await expect(page.getByRole('button', { name: 'Neuer Schlüssel', exact: true })).toHaveCount(0);

	// Chosen beforehand: a new password ends them.
	await expect(page.getByRole('switch', { name: /^Auch Schlüssel/ })).toBeChecked();
	await page.getByLabel('Aktuelles Passwort', { exact: true }).fill(newPassword);
	await page.getByLabel('Neues Passwort', { exact: true }).fill('another long password 1');
	await page
		.getByLabel('Neues Passwort wiederholen', { exact: true })
		.fill('another long password 1');
	await page.getByRole('button', { name: 'Passwort ändern', exact: true }).click();
	await expect(page.getByText(/Passwort (ist )?geändert/)).toBeVisible();
	await expect(list(page)).toHaveCount(0);
});
