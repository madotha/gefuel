import { expect, test } from './fixtures.ts';
import {
	answerTo,
	checkPage,
	confirmSetUp,
	expectHome,
	finishWizard,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	passwordStep,
	signOut,
	startSetUp,
	wrongCode
} from './totp-flow.ts';
import { nowStep } from './otp.ts';

// Needs a fresh database (./dev e2e recreates it before this file runs).
test('TOTP: a recovery code signs in once; TOTP is switched off in the settings', async ({
	page,
	guard
}) => {
	// The reused recovery code is answered with 422 on purpose.
	guard.allowFailedLoad(/^\/api\/v1\/auth\/totp$/);
	await firstRunToTotpStep(page);
	const secret = await startSetUp(page);
	const codes = await confirmSetUp(page, secret, nowStep());
	await finishWizard(page);
	await signOut(page);

	// A recovery code instead of the app, typed in capitals.
	await passwordStep(page);
	await page.getByRole('button', { name: 'Wiederherstellungscode verwenden', exact: true }).click();
	await expect(
		page.getByText('Gib einen deiner Wiederherstellungscodes ein. Jeder funktioniert nur einmal.')
	).toBeVisible();
	await checkPage(page);
	const recoveryField = page.getByLabel('Wiederherstellungscode', { exact: true });
	await recoveryField.fill(codes[0].toUpperCase());
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(200);
	await expectHome(page);
	await signOut(page);

	// The same code a second time: refused. Another one works.
	await passwordStep(page);
	await page.getByRole('button', { name: 'Wiederherstellungscode verwenden', exact: true }).click();
	await recoveryField.fill(codes[0]);
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(422);
	await expect(page.getByText(wrongCode)).toBeVisible();
	await recoveryField.fill(codes[1]);
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(200);
	await expectHome(page);

	// Settings: on, 8 codes left; switched off with the password and a recovery code.
	await page.getByRole('link', { name: 'Einstellungen', exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Einstellungen' })).toBeVisible();
	await expect(page.getByText('8', { exact: true })).toBeVisible();
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	await page.getByLabel('Code oder Wiederherstellungscode', { exact: true }).fill(codes[2]);
	await page
		.getByRole('button', { name: 'Zwei-Faktor-Anmeldung ausschalten', exact: true })
		.click();
	await expect(page.getByText('Die Zwei-Faktor-Anmeldung ist ausgeschaltet.')).toBeVisible();
	await expect(page.getByText('Aus', { exact: true })).toBeVisible();
	await checkPage(page);

	// The password alone signs in again.
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expectHome(page);
	await signOut(page);
	await page.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	expect(await answerTo(page, '/api/v1/auth/login', 'Anmelden')).toBe(200);
	await expectHome(page);
});
