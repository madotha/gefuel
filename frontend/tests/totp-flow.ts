import { checkPage, expect, initialPassword, isDesktop } from './fixtures.ts';
import { newPassword, newUsername } from './flow.ts';
import { codeAt, nowStep, secretOf } from './otp.ts';
import { test, type BrowserContext, type Page } from '@playwright/test';
import { usedStrict } from './limits.ts';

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

/**
 * Asks the API with the session of this browser, without a page. For what a test needs but does not look at; the pages for it
 * (sign-in, first run) have tests of their own.
 */
export async function ask(context: BrowserContext, path: string, data?: object, method = 'POST') {
	const { baseURL = 'http://localhost:8080' } = test.info().project.use;
	const answer = await context.request.fetch(`${baseURL}/api/v1${path}`, {
		method,
		data,
		// The server refuses changes from elsewhere (csrf.rs); a page sends this by itself.
		headers: { origin: new URL(baseURL).origin }
	});
	expect(answer.ok(), `${method} ${path}: ${answer.status()} ${await answer.text()}`).toBe(true);
	return answer.status() === 204 ? null : answer.json();
}

/** The first run on a fresh database, without its pages: the admin is signed in, at home and has no vehicle (2 strict). */
export async function freshInstance(page: Page): Promise<void> {
	usedStrict(2);
	await ask(page.context(), '/auth/login', { username: 'admin', password: initialPassword() });
	await ask(page.context(), '/me/password', {
		current_password: initialPassword(),
		new_password: newPassword,
		new_username: newUsername
	});
	const settings = { instance_name: 'Gefuel', default_language: 'de', default_currency: 'CHF' };
	await ask(page.context(), '/admin/instance', { ...settings, map_picture: 'none' }, 'PUT');
	await ask(page.context(), '/admin/setup/complete');
	await page.goto('/');
	await expectHome(page);
}

/** Signed in and at home, without the page for it (1 strict request). */
export async function signedIn(page: Page, username: string, password: string): Promise<void> {
	usedStrict(1);
	await ask(page.context(), '/auth/login', { username, password });
	await page.goto('/');
	await expectHome(page);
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
	// No picture for the map: that is the choice until another one is made.
	await expect(page.getByRole('radio', { name: 'Keine', exact: true })).toBeChecked();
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

/**
 * To a page of the same address that is not the app: nothing loads in the background there. Not about:blank: it stops the service
 * worker, and WebKit sometimes never answers the next page load then.
 */
export async function leaveApp(page: Page): Promise<void> {
	await page.goto('/api/v1/health');
}

/**
 * This browser has no session any more. The page is left first: it may still be loading something (also the page behind
 * a link the pointer happens to rest on), and that would get a 401.
 */
export async function dropSession(page: Page): Promise<void> {
	await leaveApp(page);
	await page.context().clearCookies();
}

/** The cookies of a signed-in browser, to come back to later. */
export type Session = Awaited<ReturnType<BrowserContext['cookies']>>;

/**
 * This browser goes on with another session, in one step. The page is left first, as in dropSession: it loads things in the
 * background, and would ask for its vehicles as someone else.
 */
export async function useSession(page: Page, session: Session): Promise<void> {
	await leaveApp(page);
	await page.context().addCookies(session);
}

/** Someone else takes an invitation, made through the API: the page keeps its session. */
export async function acceptElsewhere(
	page: Page,
	link: string,
	account: { username: string; display_name?: string; password: string }
): Promise<void> {
	const answer = await page.evaluate(
		async (body) => {
			const response = await fetch('/api/v1/invitations/accept', {
				method: 'POST',
				// Neither sends the session nor takes the new one.
				credentials: 'omit',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(body)
			});
			return { status: response.status, text: await response.text() };
		},
		{ token: new URL(link).hash.slice(1), ...account }
	);
	expect(answer.status, answer.text).toBe(200);
}

export async function expectHome(page: Page): Promise<void> {
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Übersicht' })).toBeVisible();
	await expect(addForm(page)).toHaveCount(0);
}

/** The form for a new stop, a sheet over the page it was opened from; its address (/add) opens it over the dashboard. */
export const addForm = (page: Page) =>
	page.getByRole('dialog', { name: 'Neuer Tankstopp', exact: true });

/** Opens the tab "Mehr" with the navigation. */
export async function openMore(page: Page): Promise<void> {
	await page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name: 'Mehr', exact: true })
		.click();
	await expectMore(page);
}

/** "More" itself is open: a page of its own on the phone; on the desktop its list, beside the vehicles. */
export async function expectMore(page: Page): Promise<void> {
	await expect(page).toHaveURL(/\/more$/);
	const name = isDesktop(page) ? 'Fahrzeuge' : 'Mehr';
	await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
	if (isDesktop(page)) await expect(moreList(page)).toBeVisible();
}

/** The list of the sections of "More" on the desktop. */
export const moreList = (page: Page) => page.getByRole('navigation', { name: 'Mehr', exact: true });

/** Opens the settings below the tab "Mehr", on the desktop the account's part of them. */
export async function openSettings(page: Page): Promise<void> {
	await openMore(page);
	const title = isDesktop(page) ? 'Konto und Anmeldung' : 'Einstellungen';
	await page.getByRole('link', { name: title, exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
}

/** Opens a page of the administration: on the desktop from the list of "Mehr", on the phone from the administration's own. */
export async function openAdmin(
	page: Page,
	name: 'Benutzer' | 'Zugang' | 'Funktionen' | 'Karte' | 'Instanz'
): Promise<void> {
	await openMore(page);
	if (!isDesktop(page)) await page.getByRole('link', { name: 'Verwaltung', exact: true }).click();
	await page.getByRole('link', { name, exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name, exact: true })).toBeVisible();
}

/** Up to "More": with the page's button, or on the desktop with the sidebar. */
export async function backToMore(page: Page): Promise<void> {
	if (isDesktop(page)) return openMore(page);
	const back = page.getByRole('button', { name: 'Zurück', exact: true });
	const deep = /\/admin\/./.test(page.url());
	await back.click();
	if (deep) {
		await expect(page).toHaveURL(/\/admin$/);
		await back.click();
	}
	await expectMore(page);
}

/** The vehicle the app shows: in the switcher at the top, or the chosen one in the sidebar. */
export async function expectVehicle(page: Page, name: string): Promise<void> {
	if (isDesktop(page)) await expect(inSidebar(page, name)).toHaveAttribute('aria-pressed', 'true');
	else await expect(switcher(page)).toHaveAccessibleName(`${name}: Fahrzeug wechseln`);
}

/** Shows another vehicle: from the switcher's sheet, or with one click in the sidebar. */
export async function useVehicle(page: Page, name: string): Promise<void> {
	if (isDesktop(page)) await inSidebar(page, name).click();
	else {
		await switcher(page).click();
		await page
			.getByRole('dialog')
			.getByRole('button', { name: new RegExp(`^${name}`) })
			.click();
	}
	await expectVehicle(page, name);
}

/** The form for a new stop has one of its own, over that of the page. */
const switcher = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ }).last();
const inSidebar = (page: Page, name: string) =>
	page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('button', { name: new RegExp(`^${name} `) });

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
