import { checkPage, expect, initialPassword, isDesktop } from './fixtures.ts';
import type { Page } from '@playwright/test';

export interface Words {
	switchTo: string;
	loginTitle: string;
	username: string;
	password: string;
	loginSubmit: string;
	loginIntro: (instance: string) => string;
	passwordTitle: string;
	current: string;
	newPassword: string;
	repeat: string;
	newUsername: string;
	passwordSubmit: string;
	setupTitle: string;
	instanceName: string;
	language: string;
	languageOption: string;
	currency: string;
	next: string;
	skip: string;
	mapTitle: string;
	totpTitle: string;
	vehicleTitle: string;
	homeTitle: string;
	noVehicle: string;
	navigation: string;
	more: string;
	signedInAs: string;
	logout: string;
}

export const german: Words = {
	switchTo: 'Deutsch',
	loginTitle: 'Anmelden',
	username: 'Benutzername',
	password: 'Passwort',
	loginSubmit: 'Anmelden',
	loginIntro: (instance) => `Melde dich bei ${instance} an.`,
	passwordTitle: 'Neues Passwort',
	current: 'Aktuelles Passwort',
	newPassword: 'Neues Passwort',
	repeat: 'Neues Passwort wiederholen',
	newUsername: 'Neuer Benutzername (optional)',
	passwordSubmit: 'Passwort speichern',
	setupTitle: 'Deine Gefuel-Instanz',
	instanceName: 'Name der Instanz',
	language: 'Standardsprache',
	languageOption: 'Deutsch',
	currency: 'Standardwährung',
	next: 'Weiter',
	skip: 'Überspringen',
	mapTitle: 'Karte für Tankstellen',
	totpTitle: 'Zwei-Faktor-Anmeldung',
	vehicleTitle: 'Dein erstes Fahrzeug',
	homeTitle: 'Übersicht',
	noVehicle: 'Noch kein Fahrzeug',
	navigation: 'Hauptnavigation',
	more: 'Mehr',
	signedInAs: 'Angemeldet als',
	logout: 'Abmelden'
};

export const english: Words = {
	switchTo: 'English',
	loginTitle: 'Sign in',
	username: 'Username',
	password: 'Password',
	loginSubmit: 'Sign in',
	loginIntro: (instance) => `Sign in to ${instance}.`,
	passwordTitle: 'New password',
	current: 'Current password',
	newPassword: 'New password',
	repeat: 'Repeat new password',
	newUsername: 'New username (optional)',
	passwordSubmit: 'Save password',
	setupTitle: 'Your Gefuel instance',
	instanceName: 'Instance name',
	language: 'Default language',
	languageOption: 'English',
	currency: 'Default currency',
	next: 'Continue',
	skip: 'Skip',
	mapTitle: 'Map of fuel stations',
	totpTitle: 'Two-factor sign-in',
	vehicleTitle: 'Your first vehicle',
	homeTitle: 'Overview',
	noVehicle: 'No vehicle yet',
	navigation: 'Main navigation',
	more: 'More',
	signedInAs: 'Signed in as',
	logout: 'Sign out'
};

export const newPassword = 'correct horse battery staple 42';
export const newUsername = 'tester';
export const instanceName = 'E2E Garage';

/**
 * The whole first run on a fresh database: initial password, forced change (with another
 * username), the wizard, the start page, sign out and in again with the new credentials.
 * Every page goes through axe and the tap-target check.
 */
export async function firstRun(page: Page, t: Words): Promise<void> {
	// A fresh instance: the start page sends a signed-out visitor to the login.
	await page.goto('/');
	await expect(page).toHaveURL(/\/login$/);
	await page.getByRole('button', { name: t.switchTo, exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: t.loginTitle })).toBeVisible();
	await checkPage(page);

	await page.getByLabel(t.username, { exact: true }).fill('admin');
	await page.getByLabel(t.password, { exact: true }).fill(initialPassword());
	await page.getByRole('button', { name: t.loginSubmit, exact: true }).click();

	// Forced password change, with an optional new username.
	await expect(page).toHaveURL(/\/password$/);
	await expect(page.getByRole('heading', { level: 1, name: t.passwordTitle })).toBeVisible();
	await checkPage(page);
	await page.getByLabel(t.current, { exact: true }).fill(initialPassword());
	await page.getByLabel(t.newPassword, { exact: true }).fill(newPassword);
	await page.getByLabel(t.repeat, { exact: true }).fill(newPassword);
	await page.getByLabel(t.newUsername, { exact: true }).fill(newUsername);
	await page.getByRole('button', { name: t.passwordSubmit, exact: true }).click();

	// Wizard: name, language, currency.
	await expect(page).toHaveURL(/\/setup$/);
	await expect(page.getByRole('heading', { level: 1, name: t.setupTitle })).toBeVisible();
	await expect(page.getByLabel(t.instanceName, { exact: true })).not.toHaveValue('');
	await checkPage(page);
	await page.getByLabel(t.instanceName, { exact: true }).fill(instanceName);
	await page.getByRole('radio', { name: t.languageOption, exact: true }).check({ force: true });
	await page.getByLabel(t.currency, { exact: true }).fill('eur');
	await page.getByRole('button', { name: t.next, exact: true }).click();

	await expect(page.getByRole('heading', { level: 1, name: t.mapTitle })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: t.next, exact: true }).click();

	await expect(page.getByRole('heading', { level: 1, name: t.totpTitle })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: t.skip, exact: true }).click();

	await expect(page.getByRole('heading', { level: 1, name: t.vehicleTitle })).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: t.skip, exact: true }).click();

	// Skipped: start page, no vehicle yet.
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { level: 1, name: t.homeTitle })).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: t.noVehicle })).toBeVisible();
	await checkPage(page);

	// The tab "More": signed in, display name and new username.
	await openMore(page, t);
	await expect(page.getByText(`@${newUsername}`, { exact: true })).toBeVisible();
	await expect(page.getByText(t.signedInAs, { exact: true })).toBeVisible();
	await checkPage(page);

	// Sign out, then in again with the new password; the wizard does not come back.
	await page.getByRole('button', { name: t.logout, exact: true }).click();
	await expect(page).toHaveURL(/\/login$/);
	await expect(page.getByText(t.loginIntro(instanceName), { exact: true })).toBeVisible();
	await checkPage(page);
	await page.getByLabel(t.username, { exact: true }).fill(newUsername);
	await page.getByLabel(t.password, { exact: true }).fill(newPassword);
	await page.getByRole('button', { name: t.loginSubmit, exact: true }).click();
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { level: 1, name: t.homeTitle })).toBeVisible();
	await openMore(page, t);
	await expect(page.getByText(`@${newUsername}`, { exact: true })).toBeVisible();
}

async function openMore(page: Page, t: Words): Promise<void> {
	await page
		.getByRole('navigation', { name: t.navigation, exact: true })
		.getByRole('link', { name: t.more, exact: true })
		.click();
	await expect(page).toHaveURL(/\/more$/);
	// On the desktop a list beside its first section, with a name of its own.
	if (isDesktop(page)) await expect(page.getByRole('navigation', { name: t.more })).toBeVisible();
	else await expect(page.getByRole('heading', { level: 1, name: t.more })).toBeVisible();
}
