import { expect, test } from './fixtures.ts';
import {
	answerTo,
	checkPage,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	passwordStep,
	signOut,
	openSettings,
	backToMore,
	skipVehicle
} from './totp-flow.ts';
import { codeAt, nowStep, secretOf } from './otp.ts';

// Needs a fresh database (./dev e2e recreates it before this file runs).
test('TOTP: skipped in the wizard, set up later in the settings; new recovery codes', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/me\/oidc$/);
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
	await openSettings(page);
	await expect(page.getByText('Aus', { exact: true })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: 'Zwei-Faktor-Anmeldung einrichten', exact: true }).click();
	// The password was typed minutes ago at most, so the server normally needs no step-up; if
	// it asks (a slow run), the page asks for the password first.
	const password = page.getByLabel('Passwort', { exact: true });
	const appLink = page.getByRole('link', { name: 'In Authenticator-App öffnen', exact: true });
	await expect(password.or(appLink)).toBeVisible();
	if (await password.isVisible()) {
		await password.fill(newPassword);
		await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	}
	await expect(appLink).toBeVisible();
	await checkPage(page);
	const secret = secretOf((await appLink.getAttribute('href')) ?? '');
	await page.getByLabel('Code aus der App', { exact: true }).fill(codeAt(secret, nowStep()));
	await page.getByRole('button', { name: 'Einschalten', exact: true }).click();
	const list = page.getByRole('list', { name: 'Wiederherstellungscodes', exact: true });
	await expect(list).toBeVisible();
	await checkPage(page);
	const codes = (await list.getByRole('listitem').allTextContents()).map((c) => c.trim());
	await page.getByRole('button', { name: 'Ich habe die Codes gespeichert', exact: true }).click();
	await expect(page.getByText('Die Zwei-Faktor-Anmeldung ist eingeschaltet.')).toBeVisible();
	await expect(page.getByText('Ein', { exact: true })).toBeVisible();
	await expect(page.getByText('10', { exact: true })).toBeVisible();

	// New recovery codes, confirmed with one of the old ones.
	await page.getByRole('button', { name: 'Neue Wiederherstellungscodes', exact: true }).click();
	await page.getByLabel('Code oder Wiederherstellungscode', { exact: true }).fill(codes[0]);
	await checkPage(page);
	await page.getByRole('button', { name: 'Neue Codes erstellen', exact: true }).click();
	await expect(password.or(list)).toBeVisible();
	if (await password.isVisible()) {
		await password.fill(newPassword);
		await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	}
	await expect(list).toBeVisible();
	await expect(
		page.getByText('Neue Wiederherstellungscodes erstellt. Die alten gelten nicht mehr.')
	).toBeVisible();
	const fresh = (await list.getByRole('listitem').allTextContents()).map((c) => c.trim());
	expect(fresh).toHaveLength(10);
	expect(fresh.filter((code) => codes.includes(code))).toEqual([]);
	await checkPage(page);
	await page.getByRole('button', { name: 'Ich habe die Codes gespeichert', exact: true }).click();
	await expect(page.getByText('10', { exact: true })).toBeVisible();

	// The section for the password cannot be loaded: said, and tried again on a tap.
	await page.route('**/api/v1/me/oidc', (route) => route.fulfill({ status: 500 }));
	await page.reload();
	await expect(page.getByText(/^Der Abschnitt „Passwort“ lässt sich nicht laden\./)).toBeVisible();
	const change = page.getByRole('button', { name: 'Passwort ändern', exact: true });
	await expect(change).toHaveCount(0);
	await checkPage(page);
	await page.unroute('**/api/v1/me/oidc');
	await page.getByRole('button', { name: 'Erneut versuchen', exact: true }).click();
	await expect(change).toBeVisible();

	// "Back" on the code step ends the waiting login on the server too.
	await backToMore(page);
	await signOut(page);
	await passwordStep(page);
	expect(await answerTo(page, '/api/v1/auth/logout', 'Zurück')).toBe(204);
	await expect(page.getByLabel('Benutzername', { exact: true })).toBeVisible();
});
