import { checkPage, expect, initialPassword } from './fixtures.ts';
import { newPassword, newUsername } from './flow.ts';
import { codeAt, nowStep, secretOf } from './otp.ts';
import type { Page } from '@playwright/test';

/**
 * Steps shared by the TOTP browser tests. Each test file runs on a fresh database, and the
 * login, password and code endpoints allow 10 requests per minute and network: a file stays
 * below that, so the tests never wait for the rate limit.
 */

export const wrongCode =
	'Falscher oder bereits verwendeter Code. Warte auf den nächsten Code der App und versuche es erneut.';

/** Clicks `button` and returns the status of the API answer to `path`. */
export async function answerTo(page: Page, path: string, button: string): Promise<number> {
	const [response] = await Promise.all([
		page.waitForResponse((r) => new URL(r.url()).pathname === path),
		page.getByRole('button', { name: button, exact: true }).click()
	]);
	return response.status();
}

/** First run on a fresh database up to the wizard's TOTP step (2 rate-limited requests). */
export async function firstRunToTotpStep(page: Page): Promise<void> {
	await page.goto('/login');
	await page.getByLabel('Benutzername', { exact: true }).fill('admin');
	await page.getByLabel('Passwort', { exact: true }).fill(initialPassword());
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expect(page).toHaveURL(/\/password$/);
	await page.getByLabel('Aktuelles Passwort', { exact: true }).fill(initialPassword());
	await page.getByLabel('Neues Passwort', { exact: true }).fill(newPassword);
	await page.getByLabel('Neues Passwort wiederholen', { exact: true }).fill(newPassword);
	await page.getByLabel('Neuer Benutzername (optional)', { exact: true }).fill(newUsername);
	await page.getByRole('button', { name: 'Passwort speichern', exact: true }).click();
	await expect(page).toHaveURL(/\/setup$/);
	await expect(page.getByLabel('Name der Instanz', { exact: true })).not.toHaveValue('');
	await page.getByLabel('Standardwährung', { exact: true }).fill('CHF');
	await page.getByRole('button', { name: 'Weiter', exact: true }).click();
	await expect(
		page.getByRole('heading', { level: 1, name: 'Zwei-Faktor-Anmeldung' })
	).toBeVisible();
}

/** The set-up as far as the secret: returns it (read from the otpauth link, as an app would). */
export async function startSetUp(page: Page): Promise<Buffer> {
	await page.getByRole('button', { name: 'Zwei-Faktor-Anmeldung einrichten', exact: true }).click();
	const appLink = page.getByRole('link', { name: 'In Authenticator-App öffnen', exact: true });
	await expect(appLink).toBeVisible();
	await expect(page.getByRole('img', { name: 'QR-Code für die Authenticator-App' })).toBeVisible();
	const uri = (await appLink.getAttribute('href')) ?? '';
	expect(uri).toMatch(/^otpauth:\/\/totp\/[^:]+:tester\?secret=[A-Z2-7]{32}&/);
	return secretOf(uri);
}

/** Confirms with the code of `step` and returns the recovery codes shown (1 request). */
export async function confirmSetUp(page: Page, secret: Buffer, step: number): Promise<string[]> {
	await page.getByLabel('Code aus der App', { exact: true }).fill(codeAt(secret, step));
	expect(await answerTo(page, '/api/v1/me/totp/confirm', 'Einschalten')).toBe(200);
	const list = page.getByRole('list', { name: 'Wiederherstellungscodes', exact: true });
	await expect(list).toBeVisible();
	const codes = (await list.getByRole('listitem').allTextContents()).map((c) => c.trim());
	expect(codes).toHaveLength(10);
	for (const code of codes) expect(code).toMatch(/^[0-9a-z]{4}-[0-9a-z]{4}-[0-9a-z]{4}$/);
	return codes;
}

/** After the recovery codes in the wizard: finish it and arrive home. */
export async function finishWizard(page: Page): Promise<void> {
	await page.getByRole('button', { name: 'Ich habe die Codes gespeichert', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
}

/** The wizard's last page, without adding a vehicle: that ends the setup. */
export async function skipVehicle(page: Page): Promise<void> {
	await expect(page.getByRole('heading', { level: 1, name: 'Dein erstes Fahrzeug' })).toBeVisible();
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
}

/** Signs in with a password (1 request) and arrives home. */
export async function signIn(page: Page, username: string, password: string): Promise<void> {
	await page.goto('/login');
	await page.getByLabel('Benutzername', { exact: true }).fill(username);
	await page.getByLabel('Passwort', { exact: true }).fill(password);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expectHome(page);
}

export async function expectHome(page: Page): Promise<void> {
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Übersicht' })).toBeVisible();
}

/** Opens the tab "Mehr" with the navigation. */
export async function openMore(page: Page): Promise<void> {
	await page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name: 'Mehr', exact: true })
		.click();
	await expectMore(page);
}

export async function expectMore(page: Page): Promise<void> {
	await expect(page).toHaveURL(/\/more$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Mehr' })).toBeVisible();
}

/** Opens a page below the tab "Mehr": settings or administration. */
export async function openFromMore(
	page: Page,
	name: 'Einstellungen' | 'Verwaltung'
): Promise<void> {
	await openMore(page);
	await page.getByRole('link', { name, exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
}

export async function signOut(page: Page): Promise<void> {
	await openMore(page);
	await page.getByRole('button', { name: 'Abmelden', exact: true }).click();
	await expect(page).toHaveURL(/\/login$/);
}

/** The password step of a login with TOTP on (1 request); the page then asks for the code. */
export async function passwordStep(page: Page): Promise<void> {
	await expect(page).toHaveURL(/\/login$/);
	await page.getByLabel('Benutzername', { exact: true }).fill(newUsername);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	expect(await answerTo(page, '/api/v1/auth/login', 'Anmelden')).toBe(202);
	await expect(page.getByText('Gib den Code aus deiner Authenticator-App ein.')).toBeVisible();
}

/** A code step later than `used` that the server accepts now. */
export function nextStep(used: number): number {
	return Math.max(used + 1, nowStep());
}

export { checkPage, newPassword, newUsername };
