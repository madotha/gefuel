import { expect, test } from './fixtures.ts';
import {
	checkPage,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	signOut,
	openFromMore,
	backToMore,
	skipVehicle
} from './totp-flow.ts';
import type { Page } from '@playwright/test';

/**
 * An invitation with single sign-on (the test identity provider, see oidc.spec.ts): the page
 * offers the provider and the password as two ways, the provider's name becomes the display
 * name, which can then be changed in the settings, and the account sets a first password.
 * Before that the admin limits the password form, which would lock out someone without the provider.
 * Needs a fresh database; the strict endpoints allow 10 requests per minute and network.
 */
const providerOrigin = 'http://oidc:9090';
const provider = 'Test-\u2060ID';

async function atProvider(page: Page, who: string): Promise<void> {
	await expect(page).toHaveURL(new RegExp(`^${providerOrigin}/authorize\\?`));
	await page.getByLabel('Subject', { exact: true }).fill(who);
	await page.getByRole('button', { name: 'Continue', exact: true }).click();
}

async function call(page: Page, path: string, body: unknown) {
	const { status, json } = await page.evaluate(
		async ([url, text]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: text
			});
			const answer = await response.text();
			return { status: response.status, json: answer ? JSON.parse(answer) : null };
		},
		[path, JSON.stringify(body)] as const
	);
	expect(status, path).toBeLessThan(300);
	return json;
}

test('invitation with single sign-on: two ways, the provider name as display name, a first password', async ({
	page,
	guard
}) => {
	// The longest flow of the suite (first run, invitation, provider, settings, two sign-ins).
	test.setTimeout(180_000);
	guard.allowOrigin(providerOrigin);

	// The admin invites someone.
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);

	// Someone with a password only, made through the API: the admin goes on in the same browser.
	const session = await page.context().cookies();
	const invited = await call(page, '/invitations', { note: null });
	await page.context().clearCookies();
	await call(page, '/invitations/accept', {
		token: new URL(invited.link).hash.slice(1),
		username: 'berta',
		password: 'a long sentence for berta'
	});
	await page.context().clearCookies();
	await page.context().addCookies(session);

	// Limiting the password form would lock that person out: asked first, and "Cancel" changes nothing.
	await openFromMore(page, 'Verwaltung');
	const limit = page
		.locator('form')
		.filter({ has: page.getByRole('group', { name: 'Anmeldung mit Passwort', exact: true }) });
	const choose = async (who: 'Alle' | 'Nur Admins') => {
		await limit.getByRole('radio', { name: who, exact: true }).check({ force: true });
		await limit.getByRole('button', { name: 'Speichern', exact: true }).click();
	};
	const mode = () =>
		page.evaluate(async () => (await (await fetch('/api/v1/instance')).json()).password_login);
	const warning = limit.getByText(/^1 Benutzer ohne Adminrechte .* nicht verbunden/);
	guard.allowFailedLoad(/^\/api\/v1\/admin\/instance\/password-login$/);
	await choose('Nur Admins');
	await expect(warning).toBeVisible();
	await checkPage(page);
	await limit.getByRole('button', { name: 'Abbrechen', exact: true }).click();
	await expect(warning).toHaveCount(0);
	expect(await mode()).toBe('all');
	await choose('Nur Admins');
	await limit.getByRole('button', { name: 'Trotzdem beschränken', exact: true }).click();
	await expect(limit.getByText('Einstellung gespeichert.', { exact: true })).toBeVisible();
	expect(await mode()).toBe('break_glass');
	await choose('Alle');
	await expect.poll(mode).toBe('all');

	await page.getByRole('button', { name: 'Einladung erstellen', exact: true }).click();
	const linkField = page.getByLabel('Link', { exact: true });
	const password = page.getByLabel('Passwort', { exact: true });
	await expect(password.or(linkField)).toBeVisible();
	if (await password.isVisible()) {
		await password.fill(newPassword);
		await page.getByRole('button', { name: 'Bestätigen', exact: true }).click();
	}
	const link = new URL(await linkField.inputValue());
	await backToMore(page);
	await signOut(page);

	// The page: account details, then the provider, then the password way.
	await page.goto(`/invite${link.hash}`);
	await expect(page.getByRole('heading', { level: 1, name: 'Einladung' })).toBeVisible();
	const providerButton = page.getByRole('button', {
		name: `Mit ${provider} registrieren`,
		exact: true
	});
	const or = page.getByText('Oder mit Passwort:', { exact: true });
	const create = page.getByRole('button', { name: 'Konto anlegen', exact: true });
	await expect(providerButton).toBeVisible();
	await expect(
		page.getByText(`Leer lassen: Mit ${provider} wird der dort hinterlegte Name verwendet`, {
			exact: false
		})
	).toBeVisible();
	const top = async (locator: ReturnType<Page['locator']>) =>
		(await locator.boundingBox())?.y ?? Number.NaN;
	const username = page.getByLabel('Benutzername', { exact: true });
	expect(await top(username)).toBeLessThan(await top(providerButton));
	expect(await top(providerButton)).toBeLessThan(await top(or));
	expect(await top(or)).toBeLessThan(await top(create));
	await checkPage(page);

	// The display name is left empty: the provider's name is used.
	await username.fill('alex');
	await providerButton.click();
	await atProvider(page, 'Alex');
	await expectHome(page);

	// The settings: profile with the username, and the display name can be changed.
	await openFromMore(page, 'Einstellungen');
	await expect(page.getByText('Profil', { exact: true })).toBeVisible();
	await expect(page.getByText('alex', { exact: true })).toBeVisible();
	const displayName = page.getByLabel('Anzeigename', { exact: true });
	await expect(displayName).toHaveValue('Alex Example');
	await checkPage(page);
	await displayName.fill('Alex Beispiel');
	await page.getByRole('button', { name: 'Anzeigename speichern', exact: true }).click();
	await expect(page.getByText('Anzeigename gespeichert.', { exact: true })).toBeVisible();
	await page.reload();
	await expect(displayName).toHaveValue('Alex Beispiel');

	// No password yet: set one (the sign-in at the provider is the step-up), then sign in with it.
	await expect(page.getByRole('button', { name: 'Passwort festlegen', exact: true })).toBeVisible();
	await expect(page.getByLabel('Aktuelles Passwort', { exact: true })).toHaveCount(0);
	await checkPage(page);
	await page.getByLabel('Neues Passwort', { exact: true }).fill('a long sentence for alex');
	await page
		.getByLabel('Neues Passwort wiederholen', { exact: true })
		.fill('a long sentence for alex');
	await page.getByRole('button', { name: 'Passwort festlegen', exact: true }).click();
	await expect(page.getByText(/^Passwort festgelegt\./)).toBeVisible();
	await expect(page.getByRole('button', { name: 'Passwort ändern', exact: true })).toBeVisible();
	await checkPage(page);
	await backToMore(page);
	await signOut(page);
	await page.getByLabel('Benutzername', { exact: true }).fill('alex');
	await page.getByLabel('Passwort', { exact: true }).fill('a long sentence for alex');
	await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
	await expectHome(page);
});
