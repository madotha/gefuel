import { expect, test } from './fixtures.ts';
import {
	checkPage,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signOut,
	openFromMore,
	openMore,
	skipVehicle
} from './totp-flow.ts';
import type { Locator, Page } from '@playwright/test';

/**
 * Single sign-on through the test identity provider (tests/oidc-provider.ts, started by
 * ./dev e2e at http://oidc:9090; the install runs with OIDC_NAME=Test-ID). Needs a fresh
 * database. The login-like endpoints allow 10 requests per minute and network: this file
 * makes 7.
 */
const providerOrigin = 'http://oidc:9090';
const provider = 'Test-\u2060ID'; // shown with a word joiner after the hyphen
const subject = 'e2e-user';

/** On the provider's page: sign in as `who`; the provider sends the browser back. */
async function atProvider(page: Page, who: string): Promise<void> {
	await expect(page).toHaveURL(new RegExp(`^${providerOrigin}/authorize\\?`));
	await page.getByLabel('Subject', { exact: true }).fill(who);
	await page.getByRole('button', { name: 'Continue', exact: true }).click();
}

/** Clicks `button` until `result` shows; if the server asks for the password again first, types it. */
async function withStepUp(page: Page, button: Locator, result: Locator): Promise<void> {
	await button.click();
	const password = page.getByLabel('Passwort', { exact: true });
	await expect(password.or(result)).toBeVisible();
	if (await password.isVisible()) {
		await password.fill(newPassword);
		await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	}
	await expect(result).toBeVisible();
}

test('single sign-on: linked in the wizard, signs in without the password, break-glass, linked again in the settings', async ({
	page,
	guard
}) => {
	guard.allowOrigin(providerOrigin);

	// The wizard has a step for single sign-on; linking needs no step-up (the password
	// was typed just now).
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Single Sign-on' })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: `${provider} verbinden`, exact: true }).click();
	await atProvider(page, subject);
	await expect(page).toHaveURL(/\/setup\?oidc=linked$/);
	await expect(page.getByText(`${provider} ist verbunden.`, { exact: true })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: 'Weiter', exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Dein erstes Fahrzeug' })).toBeVisible();
	await skipVehicle(page);
	await expectHome(page);

	// Sign in through the provider: no password, no Gefuel code.
	await signOut(page);
	await expect(page.getByText('Oder mit deinem Passwort anmelden:')).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: `Mit ${provider} anmelden`, exact: true }).click();
	await atProvider(page, subject);
	await expectHome(page);
	await openMore(page);
	await expect(page.getByText(`@${newUsername}`, { exact: true })).toBeVisible();

	// The settings show the link; the admin limits the password form to admins, in the administration.
	await openFromMore(page, 'Einstellungen');
	await expect(page.getByText(new RegExp(`^${subject}, verbunden seit `))).toBeVisible();
	await expect(page.getByRole('group', { name: 'Anmeldung mit Passwort' })).toHaveCount(0);
	await checkPage(page);
	await openFromMore(page, 'Verwaltung');
	const form = page
		.locator('form')
		.filter({ has: page.getByRole('group', { name: 'Anmeldung mit Passwort', exact: true }) });
	await form.getByRole('radio', { name: 'Nur Admins', exact: true }).check({ force: true });
	await checkPage(page);
	await withStepUp(
		page,
		form.getByRole('button', { name: 'Speichern', exact: true }),
		page.getByText('Einstellung gespeichert.', { exact: true })
	);

	// Signed out: the password form hides behind the admins' button. A provider account
	// that is linked to nobody does not sign in.
	await signOut(page);
	await expect(
		page.getByText('Die Anmeldung mit Passwort ist Administratoren vorbehalten.')
	).toBeVisible();
	await expect(page.getByLabel('Passwort', { exact: true })).toBeHidden();
	await checkPage(page);
	await page.getByRole('button', { name: `Mit ${provider} anmelden`, exact: true }).click();
	await atProvider(page, 'stranger');
	await expect(page).toHaveURL(/\/login\?oidc_error=not_linked$/);
	await expect(
		page.getByText('Dieses Konto des Anmeldedienstes ist mit keinem Gefuel-Konto verbunden.', {
			exact: false
		})
	).toBeVisible();
	await checkPage(page);

	// The admin still has the password (break-glass).
	await page.getByRole('button', { name: 'Anmeldung für Administratoren', exact: true }).click();
	await page.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expectHome(page);

	// Disconnect and connect again in the settings.
	await openFromMore(page, 'Einstellungen');
	await withStepUp(
		page,
		page.getByRole('button', { name: `${provider} trennen`, exact: true }),
		page.getByText(`${provider} ist getrennt.`, { exact: true })
	);
	await expect(page.getByText('Nicht verbunden', { exact: true })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: `${provider} verbinden`, exact: true }).click();
	await atProvider(page, subject);
	await expect(page).toHaveURL(/\/settings\?oidc=linked$/);
	await expect(
		page.getByText(`${provider} ist verbunden. Du kannst dich jetzt damit anmelden.`)
	).toBeVisible();
	await expect(page.getByText(new RegExp(`^${subject}, verbunden seit `))).toBeVisible();
	await checkPage(page);
});
