import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import {
	expectHome,
	firstRunToTotpStep,
	openAdmin,
	openSettings,
	signOut,
	skipVehicle
} from './totp-flow.ts';

/** The administration, what no other file tests: its groups (and those of the settings), the instance's own details. Needs a fresh database. */

test('the details of the instance: refused and saved, and used at once', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/admin\/instance$/);
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
	// The groups of both pages, in their order.
	const groups = page.getByRole('main').getByRole('heading', { level: 2 });
	await openSettings(page);
	await expect(groups).toHaveText(
		isDesktop(page)
			? ['Profil', 'Anmeldung und Sicherheit']
			: [
					'Profil',
					'Fahrzeuge und Tankstopps',
					'Anmeldung und Sicherheit',
					'Importieren',
					'Exportieren'
				]
	);
	// Every part of the administration is a page of its own.
	for (const name of ['Benutzer', 'Zugang', 'Funktionen', 'Karte', 'Instanz'] as const) {
		await openAdmin(page, name);
		await checkPage(page);
	}

	const name = page.getByLabel('Name der Instanz', { exact: true });
	const currency = page.getByLabel('Standardwährung', { exact: true });
	const save = page.getByRole('button', { name: 'Angaben speichern', exact: true });
	const saved = page.getByText('Angaben gespeichert.', { exact: true });
	await expect(currency).toHaveValue('CHF');
	await expect(
		page.getByRole('main').getByRole('radio', { name: 'Deutsch', exact: true })
	).toBeChecked();

	// A switch of another page, to see that it stays as it is.
	await page.goto('/admin/features');
	const prices = page.getByRole('switch', { name: 'Seite mit Links zu Spritpreisen' });
	await prices.click();
	await expect(prices).not.toBeChecked();
	await expect(prices).toBeEnabled();

	await page.goto('/admin/instance');
	await expect(currency).toHaveValue('CHF');
	await name.fill('Garage Muster');
	await currency.fill('XQX');
	await save.click();
	await expect(currency).toHaveAttribute('aria-invalid', 'true');
	await expect(saved).toHaveCount(0);
	await checkPage(page);
	await currency.fill('eur');
	await save.click();
	await expect(saved).toBeVisible();
	await expect(currency).toHaveValue('EUR');
	await expect(currency).not.toHaveAttribute('aria-invalid', 'true');
	await expect(page).toHaveTitle('Garage Muster');

	await page.reload();
	await expect(name).toHaveValue('Garage Muster');
	await expect(currency).toHaveValue('EUR');
	await page.goto('/admin/features');
	await expect(prices).toBeEnabled();
	await expect(prices).not.toBeChecked();
	await page.goto('/more');
	await signOut(page);
	await expect(page.getByText('Melde dich bei Garage Muster an.', { exact: true })).toBeVisible();
});
