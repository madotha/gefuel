import { expect, isDesktop, test } from './fixtures.ts';
import { codeAt, nowStep, secretOf } from './otp.ts';
import {
	checkPage,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signOut,
	openFromMore,
	openMore,
	backToMore,
	expectMore,
	skipVehicle
} from './totp-flow.ts';
import type { Page } from '@playwright/test';

/**
 * Invitations and the admin's user list. Needs a fresh database (./dev e2e recreates it
 * before this file runs). The strict endpoints (login, password, invitation, code) allow 10
 * requests per minute and network; this file needs 8.
 */

const invitedPassword = 'a long sentence for the invited person';

/** Types the password again if the page asks for it (step-up), then goes on. */
async function confirmIfAsked(page: Page, next: ReturnType<Page['getByRole']>) {
	const password = page.getByLabel('Passwort', { exact: true });
	await expect(password.or(next)).toBeVisible();
	if (await password.isVisible()) {
		await password.fill(newPassword);
		await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	}
	await expect(next).toBeVisible();
}

async function signIn(page: Page, username: string, password: string) {
	await expect(page).toHaveURL(/\/login$/);
	await page.getByLabel('Benutzername', { exact: true }).fill(username);
	await page.getByLabel('Passwort', { exact: true }).fill(password);
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
}

test('an admin invites someone, who signs up with a password; the admin resets their TOTP and disables them', async ({
	page,
	guard
}) => {
	// First run (2 strict requests), straight home.
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);

	// The admin creates an invitation; its link is shown once.
	await openFromMore(page, 'Verwaltung');
	await expect(page.getByRole('heading', { level: 1, name: 'Verwaltung' })).toBeVisible();
	await expect(page.getByText('Keine offenen Einladungen', { exact: true })).toBeVisible();
	await checkPage(page);
	await page.getByLabel('Für wen? (optional)', { exact: true }).fill('Mia');
	await page.getByRole('button', { name: 'Einladung erstellen', exact: true }).click();
	const linkField = page.getByLabel('Link', { exact: true });
	await confirmIfAsked(page, linkField);
	const link = new URL(await linkField.inputValue());
	expect(link.pathname).toBe('/invite');
	expect(link.hash).toMatch(/^#[A-Za-z0-9_-]{43}$/);
	await expect(page.getByText(`Von ${newUsername}, gilt bis`, { exact: false })).toBeVisible();
	await checkPage(page);
	await backToMore(page);
	await signOut(page);

	// The invited person opens the link: the token leaves the address bar at once (1 request).
	await page.goto(`/invite${link.hash}`);
	await expect(page.getByRole('heading', { level: 1, name: 'Einladung' })).toBeVisible();
	await expect(page.getByText(`lädt dich zu`, { exact: false })).toBeVisible();
	await expect(page).toHaveURL(/\/invite$/);
	expect(await page.evaluate(() => window.location.hash)).toBe('');
	expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain(
		link.hash.slice(1)
	);
	await checkPage(page);
	await page.getByLabel('Benutzername', { exact: true }).fill('mia');
	await page.getByLabel('Anzeigename (optional)', { exact: true }).fill('Mia');
	await page.getByLabel('Passwort', { exact: true }).fill(invitedPassword);
	await page.getByLabel('Passwort wiederholen', { exact: true }).fill(invitedPassword);
	// Accepting signs the new account in (1 request).
	await page.getByRole('button', { name: 'Konto anlegen', exact: true }).click();
	await expectHome(page);
	await openMore(page);
	await expect(page.getByText('@mia', { exact: true })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Verwaltung', exact: true })).toHaveCount(0);
	await checkPage(page);

	// The link is used up.
	guard.allowFailedLoad(/^\/api\/v1\/invitations\/check$/);
	await page.goto(`/invite${link.hash}`);
	await expect(page.getByText('Diese Einladung gilt nicht (mehr)', { exact: false })).toBeVisible();
	await checkPage(page);

	// Mia sees her profile and changes the display name.
	await page.goto('/settings');
	await expect(page.getByText('Profil', { exact: true })).toBeVisible();
	await expect(page.getByLabel('Anzeigename', { exact: true })).toHaveValue('Mia');
	await page.getByLabel('Anzeigename', { exact: true }).fill('Mia Example');
	await page.getByRole('button', { name: 'Anzeigename speichern', exact: true }).click();
	await expect(page.getByText('Anzeigename gespeichert.', { exact: true })).toBeVisible();
	await checkPage(page);

	// Mia turns on TOTP (1 request).
	await page.getByRole('button', { name: 'Zwei-Faktor-Anmeldung einrichten', exact: true }).click();
	const appLink = page.getByRole('link', { name: 'In Authenticator-App öffnen', exact: true });
	await expect(appLink).toBeVisible();
	const secret = secretOf((await appLink.getAttribute('href')) ?? '');
	await page.getByLabel('Code aus der App', { exact: true }).fill(codeAt(secret, nowStep()));
	await page.getByRole('button', { name: 'Einschalten', exact: true }).click();
	await page.getByRole('button', { name: 'Ich habe die Codes gespeichert', exact: true }).click();
	await expect(page.getByText('Die Zwei-Faktor-Anmeldung ist eingeschaltet.')).toBeVisible();
	await backToMore(page);
	await signOut(page);

	// The admin signs in (1 request) and finds Mia in the list.
	await signIn(page, newUsername, newPassword);
	await expectHome(page);
	await openFromMore(page, 'Verwaltung');
	// Every row of the user list starts at the same left edge, and so do the dividers.
	const rows = isDesktop(page)
		? page.getByRole('row').getByRole('button')
		: page.getByRole('button', { name: / @\S+ · (Admin|Mitglied)/ });
	await expect(rows.nth(1)).toBeVisible();
	const lefts = await rows.evaluateAll((buttons) =>
		buttons.map((button) => Math.round(button.getBoundingClientRect().left))
	);
	expect(lefts.length).toBeGreaterThan(1);
	expect(new Set(lefts).size).toBe(1);
	const mia = page.getByRole('button', { name: /^Mia Example @mia/ });
	/** Her account: on the phone it takes the place of the list, on the desktop it is the sheet beside the table. */
	const opened = page.getByRole(isDesktop(page) ? 'dialog' : 'main');
	await mia.click();
	await expect(opened.getByText('Passwort, Zwei-Faktor', { exact: true })).toBeVisible();
	await checkPage(page);

	// TOTP reset with the step-up: the admin signed in a moment ago, so the server is made to
	// ask once here; the password typed again (1 request) lets the reset go through.
	const totpPath = /\/api\/v1\/admin\/users\/[^/]+\/totp$/;
	guard.allowFailedLoad(totpPath);
	await page.route(
		(url) => totpPath.test(url.pathname),
		(route) =>
			route.fulfill({
				status: 403,
				contentType: 'application/problem+json',
				body: JSON.stringify({ status: 403, code: 'reauthentication_required' })
			}),
		{ times: 1 }
	);
	await page
		.getByRole('button', { name: 'Zwei-Faktor-Anmeldung zurücksetzen', exact: true })
		.click();
	await expect(
		page.getByText('Die Zwei-Faktor-Anmeldung ausschalten?', { exact: false })
	).toBeVisible();
	await checkPage(page);
	await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	await expect(page.getByText('Bitte bestätige zuerst dein Passwort.')).toBeVisible();
	await checkPage(page);
	await page.getByLabel('Passwort', { exact: true }).fill(newPassword);
	await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	await expect(
		page.getByText('Zwei-Faktor-Anmeldung zurückgesetzt.', { exact: true })
	).toBeVisible();
	await expect(opened.getByText('Passwort', { exact: true })).toBeVisible();

	// Disabling ends Mia's sessions and her sign-in.
	await page.getByRole('button', { name: 'Deaktivieren', exact: true }).click();
	await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	await expect(
		page.getByText('Konto deaktiviert; alle Sitzungen sind beendet.', { exact: true })
	).toBeVisible();
	await expect(page.getByText('Mitglied · deaktiviert', { exact: true })).toBeVisible();
	await expect(page.getByRole('button', { name: 'Aktivieren', exact: true })).toBeVisible();
	await checkPage(page);

	// "Back" goes up one level: to the list, then to the tab it was opened from; the back gesture does the same.
	const enable = page.getByRole('button', { name: 'Aktivieren', exact: true });
	await page
		.getByRole('button', { name: isDesktop(page) ? 'Schließen' : 'Zurück', exact: true })
		.click();
	await expect(enable).toBeHidden();
	await expect(mia).toBeVisible();
	await mia.click();
	await expect(enable).toBeVisible();
	await page.goBack();
	await expect(enable).toBeHidden();
	await expect(mia).toBeVisible();
	await page
		.getByRole('button', { name: isDesktop(page) ? 'Mehr' : 'Zurück', exact: true })
		.click();
	await expectMore(page);
	await signOut(page);

	// 1 request: refused like a wrong password.
	guard.allowFailedLoad(/^\/api\/v1\/auth\/login$/);
	await signIn(page, 'mia', invitedPassword);
	await expect(page.getByText('Benutzername oder Passwort ist falsch.')).toBeVisible();
});
