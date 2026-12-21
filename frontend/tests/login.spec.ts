import { checkPage, expect, initialPassword, test } from './fixtures.ts';

// Needs a database that was just created (no user has logged in yet).
test('a wrong password shows the generic error and stays on the login', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/auth\/login$/);
	await page.goto('/login');
	await page.getByLabel('Benutzername', { exact: true }).fill('admin');
	await page.getByLabel('Passwort', { exact: true }).fill(`${initialPassword()}-wrong`);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expect(page.getByText('Benutzername oder Passwort ist falsch.')).toBeVisible();
	await expect(page).toHaveURL(/\/login$/);
	// The same message for an unknown user: nothing tells the two cases apart.
	await page.getByLabel('Benutzername', { exact: true }).fill('nobody');
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expect(page.getByText('Benutzername oder Passwort ist falsch.')).toBeVisible();
	await checkPage(page);
});

test('a deep link to a protected page leads to the login', async ({ page }) => {
	for (const path of ['/setup', '/password', '/no/such/page']) {
		await page.goto(path);
		await expect(page).toHaveURL(/\/login$/);
		await expect(page.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
	}
	await checkPage(page);
});
