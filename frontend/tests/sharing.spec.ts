import type { Browser, BrowserContext, Locator, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, newDevice, test } from './fixtures.ts';
import { countStrict, roomFor } from './limits.ts';
import { codeAt, nowStep, secretOf } from './otp.ts';
import {
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	nextStep,
	openFromMore,
	skipVehicle
} from './totp-flow.ts';

/**
 * Sharing a vehicle, with real accounts. The tests run in this order on one fresh database (./dev e2e recreates it
 * before this file runs); the first one makes the accounts. Their sessions are used again, because signing in,
 * accepting a link and confirming the password are limited to 10 per minute together.
 */

// A step that finds nothing to tap ends its test soon, not after the minutes the whole flow may take.
test.use({ actionTimeout: 15_000 });
test.beforeEach(({ context }) => countStrict(context));

type Cookies = Awaited<ReturnType<BrowserContext['cookies']>>;
interface Account {
	username: string;
	name: string;
	password: string;
	id: string;
	session: Cookies;
}
const account = (username: string, name: string): Account => ({
	username,
	name,
	password: `a long sentence for ${username}`,
	id: '',
	session: []
});
const admin: Account = { ...account(newUsername, newUsername), password: newPassword };
const mia = account('mia', 'Mia Example');
const jonas = account('jonas', 'Jonas Example');
const lea = account('lea', 'Lea Muster');
const otherLea = account('lea.muster', 'Lea Muster');
let kombi = '';

const button = (scope: Page | Locator, name: string) =>
	scope.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const sheet = (page: Page) => page.getByRole('dialog');
const sheetTitle = (page: Page, name: string) =>
	sheet(page).getByRole('heading', { level: 2, name, exact: true });
const toast = (page: Page) => page.locator('.messages');
/** "Shared with": who is in the list, as "name|role". */
const people = (page: Page) =>
	page
		.locator('.sharing > section li')
		.evaluateAll((rows) =>
			rows.map((row) =>
				['.name', '.pill']
					.map((part) => row.querySelector(part)?.textContent?.replace(/\s+/g, ' ').trim())
					.join('|')
			)
		);
const expectPeople = (page: Page, wanted: string[]) =>
	expect.poll(() => people(page)).toEqual(wanted);
const memberRow = (page: Page, name: string) =>
	page.locator('.sharing > section').getByRole('button', { name: new RegExp(`^${name}`) });
/** Someone in the list of accounts. */
const candidate = (page: Page, name: string | RegExp) =>
	sheet(page).locator('.person').filter({ hasText: name });
/** On its label, which waits until the sheet stands still. */
const role = (page: Page, name: string) =>
	sheet(page).locator('.segments label').filter({ hasText: name }).click();

/** Calls the API as the signed-in user, as another device of theirs would. */
async function call(page: Page, method: string, path: string, body?: unknown) {
	return page.evaluate(
		async ([verb, url, json]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: verb as string,
				...(json === undefined
					? {}
					: { headers: { 'content-type': 'application/json' }, body: JSON.stringify(json) })
			});
			const text = await response.text();
			return { status: response.status, json: text ? JSON.parse(text) : null };
		},
		[method, path, body] as const
	);
}

/** From now on this browser is signed in as `who`. */
async function become(page: Page, who: Account, path = '/'): Promise<void> {
	// The new session replaces the old one in one step. Clearing first left a moment without any: a request of the page
	// that was still loading then got a 401.
	if (who.session.length > 0) await page.context().addCookies(who.session);
	else {
		await page.context().clearCookies();
		// A failed test starts a new worker, which knows nothing of the first one.
		await page.goto('/login');
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		const { username, password } = who;
		await roomFor(1);
		expect((await call(page, 'POST', '/auth/login', { username, password })).status).toBe(200);
		who.id = (await call(page, 'GET', '/me')).json.id;
		who.session = await page.context().cookies();
	}
	await page.goto(path);
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
}

/** Another device, on which `who` is signed in. */
async function device(browser: Browser, who: Account, path = '/'): Promise<Page> {
	const context = await newDevice(browser);
	countStrict(context);
	const page = await context.newPage();
	await become(page, who, path);
	return page;
}

/** The vehicle of these tests, also after a failed test. */
async function openKombi(page: Page, who: Account, shared = 'Geteilt mit'): Promise<void> {
	await become(page, who, '/vehicles');
	if (!kombi) {
		const all = (await call(page, 'GET', '/vehicles')).json as { id: string; name: string }[];
		kombi = all.find((vehicle) => vehicle.name === 'Familienkombi')?.id ?? '';
	}
	await page.goto(`/vehicles/${kombi}`);
	await expect(pageTitle(page, 'Familienkombi')).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: shared })).toBeVisible();
}

/** The server asks once to confirm who the user is, as it does ten minutes after the last sign-in. */
async function askForStepUp(page: Page, method: string, path: RegExp): Promise<void> {
	let asked = false;
	await page.route(
		(url) => path.test(url.pathname),
		(route) => {
			if (asked || route.request().method() !== method) return route.fallback();
			asked = true;
			return route.fulfill({
				status: 403,
				contentType: 'application/problem+json',
				body: JSON.stringify({ status: 403, code: 'reauthentication_required' })
			});
		}
	);
}
async function confirmPassword(page: Page, who: Account): Promise<void> {
	await expect(page.getByText('Bitte bestätige zuerst dein Passwort.')).toBeVisible();
	await checkPage(page);
	await field(page, 'Passwort').fill(who.password);
	await roomFor(1);
	await button(page, 'Bestätigen').click();
}

const listSwitch = (page: Page) => page.getByRole('switch', { name: 'Aus der Liste', exact: true });
const linkSwitch = (page: Page) => page.getByRole('switch', { name: 'Per Link', exact: true });

test('the two switches in the administration, in every combination', async ({
	page,
	browser,
	guard
}) => {
	test.setTimeout(240_000);
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	admin.session = await page.context().cookies();
	admin.id = (await call(page, 'GET', '/me')).json.id;

	// The other accounts, each on a device of its own.
	for (const who of [mia, jonas, lea, otherLea]) {
		const { json } = await call(page, 'POST', '/invitations', { note: null });
		const context = await newDevice(browser);
		countStrict(context);
		const elsewhere = await context.newPage();
		await elsewhere.goto('/login');
		const made = await call(elsewhere, 'POST', '/invitations/accept', {
			token: new URL(json.link).hash.slice(1),
			username: who.username,
			display_name: who.name,
			password: who.password
		});
		expect(made.status).toBe(200);
		who.id = made.json.id;
		who.session = await context.cookies();
		await context.close();
	}

	const owner = await device(browser, mia);
	const made = await call(owner, 'POST', '/vehicles', {
		name: 'Familienkombi',
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	expect(made.status).toBe(201);
	kombi = made.json.id;
	/** What Mia finds on her vehicle's page. */
	const expectWays = async (list: boolean, link: boolean) => {
		await owner.goto(`/vehicles/${kombi}`);
		await expectPeople(owner, ['Mia Example (du)|Besitzer']);
		await expect(button(owner, 'Person hinzufügen')).toHaveCount(list ? 1 : 0);
		await expect(button(owner, 'Link erstellen')).toHaveCount(link ? 1 : 0);
		await expect(
			owner.getByText('Teilen ist auf dieser Instanz ausgeschaltet.', { exact: false })
		).toHaveCount(list || link ? 0 : 1);
		await expect(owner.getByText('Noch mit niemandem geteilt.', { exact: false })).toHaveCount(
			list || link ? 1 : 0
		);
		await checkPage(owner);
	};

	await openFromMore(page, 'Verwaltung');
	await expect(listSwitch(page)).toBeEnabled();
	await expect(listSwitch(page)).not.toBeChecked();
	await expect(linkSwitch(page)).toBeChecked();
	await expect(
		page.getByText('Dann sieht jeder Benutzer die Namen aller anderen.', { exact: false })
	).toBeVisible();
	await checkPage(page);
	await expectWays(false, true);

	// Switching links off ends the open ones: that is asked, and "no" changes nothing.
	const open = await call(owner, 'POST', `/vehicles/${kombi}/invitations`, { role: 'member' });
	expect(open.status).toBe(201);
	const openLinks = async () =>
		(await call(owner, 'GET', `/vehicles/${kombi}/invitations`)).json.length;
	for (const no of [
		() => button(sheet(page), 'Abbrechen').click(),
		() => page.goBack(),
		() => page.keyboard.press('Escape')
	]) {
		await linkSwitch(page).click();
		await expect(sheetTitle(page, '„Per Link“ ausschalten?')).toBeVisible();
		await expect(sheet(page).getByText('Alle offenen Links enden sofort')).toBeVisible();
		await no();
		await expect(sheet(page)).toBeHidden();
		await expect(linkSwitch(page)).toBeChecked();
	}
	expect(await openLinks()).toBe(1);
	await linkSwitch(page).click();
	await checkPage(page);
	await button(sheet(page), 'Ausschalten').click();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(linkSwitch(page)).not.toBeChecked();
	expect(await openLinks()).toBe(0);
	await expectWays(false, false);

	// The list, with the step-up in between; cancelled first.
	guard.allowFailedLoad(/^\/api\/v1\/admin\/instance$/);
	await askForStepUp(page, 'PUT', /\/admin\/instance$/);
	await listSwitch(page).click();
	await expect(sheetTitle(page, '„Aus der Liste“ einschalten?')).toBeVisible();
	await button(sheet(page), 'Abbrechen').click();
	await expect(listSwitch(page)).not.toBeChecked();
	await askForStepUp(page, 'PUT', /\/admin\/instance$/);
	await listSwitch(page).click();
	await confirmPassword(page, admin);
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(sheet(page)).toBeHidden();
	await expect(listSwitch(page)).toBeChecked();
	await expectWays(true, false);

	await linkSwitch(page).click();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(sheet(page)).toHaveCount(0);
	await page.reload();
	await expect(linkSwitch(page)).toBeChecked();
	await expect(listSwitch(page)).toBeChecked();
	await expectWays(true, true);
	await owner.context().close();
});

test('from the list: the other person has the vehicle at once and logs a stop', async ({
	page,
	guard
}) => {
	test.setTimeout(180_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/members$/);
	await openKombi(page, mia);
	await button(page, 'Person hinzufügen').click();
	await expect(sheetTitle(page, 'Person hinzufügen')).toBeFocused();

	// Everyone but Mia, right away; only the two people with the same name show their username.
	await expect(sheet(page).locator('.person')).toHaveCount(4);
	await expect(sheet(page).getByText('4 Personen', { exact: true })).toBeVisible();
	await expect(sheet(page).locator('.username')).toHaveText(['@lea', '@lea.muster']);
	await expect(button(page, 'Person wählen')).toBeDisabled();
	await expect(sheet(page).getByRole('radio', { name: 'Mitglied', exact: true })).toBeChecked();
	await expect(sheet(page).getByText('Erfasst und bearbeitet Tankstopps.')).toBeVisible();
	await checkPage(page);

	// The search is the server's, without a request per key.
	let searches = 0;
	page.on('request', (request) => {
		if (request.url().includes('/member-candidates')) searches += 1;
	});
	const search = sheet(page).getByRole('searchbox', { name: 'Name suchen', exact: true });
	await search.pressSequentially('lea mus', { delay: 30 });
	await expect(sheet(page).locator('.person')).toHaveCount(2);
	expect(searches).toBeLessThan(4);
	await search.fill('niemand');
	await expect(sheet(page).getByText('Niemand mit diesem Namen', { exact: false })).toBeVisible();
	await expect(button(page, 'Person wählen')).toHaveCount(0);
	await checkPage(page);

	// With the keyboard alone; the step-up comes in between, and the choice survives it.
	await search.fill('jonas');
	await expect(sheet(page).locator('.person')).toHaveCount(1);
	await sheet(page).getByRole('radio', { name: 'Jonas Example' }).focus();
	await page.keyboard.press('Space');
	await expect(button(page, 'Jonas Example hinzufügen')).toBeEnabled();
	await askForStepUp(page, 'POST', /\/members$/);
	await button(page, 'Jonas Example hinzufügen').click();
	await confirmPassword(page, mia);
	await expect(sheet(page)).toBeHidden();
	await expect(toast(page)).toContainText('Jonas Example hat jetzt Zugriff.');
	await expectPeople(page, ['Mia Example (du)|Besitzer', 'Jonas Example|Mitglied']);
	await expect(button(page, 'Person hinzufügen')).toBeFocused();

	// The second of the two with the same name, read-only.
	await button(page, 'Person hinzufügen').click();
	await candidate(page, '@lea.muster').click();
	await role(page, 'Nur lesen');
	await expect(sheet(page).getByText('Sieht alles, ändert nichts.')).toBeVisible();
	await button(page, 'Lea Muster hinzufügen').click();
	await expectPeople(page, [
		'Mia Example (du)|Besitzer',
		'Jonas Example|Mitglied',
		'Lea Muster|Nur lesen'
	]);
	const members = (await call(page, 'GET', `/vehicles/${kombi}/members`)).json;
	expect(members[1].user_id).toBe(otherLea.id);
	await checkPage(page);

	// Jonas: the vehicle is there, without the owner's controls, and he logs a stop.
	await openKombi(page, jonas);
	await expectPeople(page, [
		'Mia Example|Besitzer',
		'Jonas Example (du)|Mitglied',
		'Lea Muster|Nur lesen'
	]);
	await expect(page.getByText('Nur Mia Example kann diese Liste ändern.')).toBeVisible();
	await expect(page.locator('.sharing').getByRole('button')).toHaveText(['Fahrzeug verlassen']);
	for (const name of ['Person hinzufügen', 'Link erstellen', 'Fahrzeug löschen']) {
		await expect(button(page, name)).toHaveCount(0);
	}
	await checkPage(page);
	await page.goto('/add');
	const input = (name: string) => field(page, name).and(page.locator('input:not([type=radio])'));
	await input('Liter').fill('40');
	await input('Bezahlter Preis').fill('72');
	await input('Kilometerstand').fill('12000');
	await page.locator('.footer button[type=submit]').click();
	await expect(page.locator('.footer')).toHaveCount(0);
	await expectHome(page);

	// Mia sees it.
	await become(page, mia, '/history');
	const stops = isDesktop(page)
		? page.locator('tr.stop')
		: page.getByRole('main').locator('a[href^="/history/"]');
	await expect(stops).toHaveCount(1);
	await expect(stops.first()).toContainText('72.00');
});

test('a read-only member is offered nothing that writes', async ({ page }) => {
	await become(page, otherLea);
	const add = page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name: 'Tankstopp erfassen', exact: true });
	await expect(add).toHaveAttribute('aria-disabled', 'true');
	await expect(page.getByText('72.00', { exact: true }).first()).toBeVisible();
	await page.goto('/history');
	await page.getByRole('main').locator('a[href^="/history/"]').first().click();
	await expect(page.getByText('Du kannst dieses Fahrzeug nur ansehen.')).toBeVisible();
	await expect(button(page, 'Bearbeiten')).toHaveCount(0);
	await expect(button(page, 'Löschen')).toHaveCount(0);
	await page.goto('/add');
	await expect(
		page.getByText('Dieses Fahrzeug kannst du nur ansehen.', { exact: false })
	).toBeVisible();
	await expect(page.locator('.footer button[type=submit]')).toBeDisabled();
	await openKombi(page, otherLea);
	await expect(page.getByRole('main').getByRole('button')).toHaveText([
		'Zurück',
		'Fahrzeug verlassen',
		// Reads only: every role may export.
		/^\s*Tankstopps als CSV exportieren/
	]);
	await checkPage(page);
});

test('change a role, remove, leave and hand over, while the others have the app open', async ({
	page,
	browser,
	guard
}) => {
	test.setTimeout(240_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+/);
	await openKombi(page, mia);

	// Jonas edits a stop when Mia makes him a reader.
	const his = await device(browser, jonas, '/history');
	await his.getByRole('main').locator('a[href^="/history/"]').first().click();
	await button(his, 'Bearbeiten').click();
	await expect(
		his.getByRole('heading', { name: 'Tankstopp bearbeiten', exact: true })
	).toBeVisible();

	await memberRow(page, 'Jonas Example').click();
	await expect(sheetTitle(page, 'Zugriff ändern')).toBeVisible();
	await checkPage(page);
	await role(page, 'Nur lesen');
	await expect(sheet(page).getByText('Rolle gespeichert.')).toBeAttached();
	await page.goBack();
	await expect(sheet(page)).toBeHidden();
	await expectPeople(page, [
		'Mia Example (du)|Besitzer',
		'Jonas Example|Nur lesen',
		'Lea Muster|Nur lesen'
	]);

	await field(his, 'Liter').fill('41');
	await his.locator('.footer button[type=submit]').click();
	await expect(
		his.getByText('Du darfst die Tankstopps dieses Fahrzeugs nicht mehr ändern.', { exact: false })
	).toBeVisible();
	await expect(toast(his)).toContainText('„Familienkombi“ kannst du jetzt nur noch ansehen.');

	// Removing asks once; "no" leads back to the sheet.
	await memberRow(page, 'Jonas Example').click();
	await button(page, 'Aus dem Fahrzeug entfernen').click();
	await expect(sheetTitle(page, 'Jonas Example entfernen?')).toBeFocused();
	await checkPage(page);
	await button(sheet(page), 'Abbrechen').click();
	await expect(sheetTitle(page, 'Zugriff ändern')).toBeVisible();
	await button(page, 'Aus dem Fahrzeug entfernen').click();
	await button(page, 'Entfernen').click();
	await expect(toast(page)).toContainText('Jonas Example hat keinen Zugriff mehr.');
	await expectPeople(page, ['Mia Example (du)|Besitzer', 'Lea Muster|Nur lesen']);

	// Jonas' app says so instead of showing an error.
	await his.goto('/');
	await expect(his.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	expect(
		(await call(page, 'POST', `/vehicles/${kombi}/members`, { user_id: jonas.id, role: 'member' }))
			.status
	).toBe(201);
	await his.goto('/history');
	await expect(his.getByRole('main').locator('a[href^="/history/"]')).toHaveCount(1);
	expect((await call(page, 'DELETE', `/vehicles/${kombi}/members/${jonas.id}`)).status).toBe(204);
	await his.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
	await expect(toast(his)).toContainText('„Familienkombi“ ist weg');
	await expect(his.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	await his.context().close();

	// Leaving asks once and leads back to the list; the default vehicle is gone with it.
	await openKombi(page, otherLea);
	await button(page, 'Zurück').click();
	await page
		.getByRole('main')
		.getByRole('link', { name: /^Familienkombi/ })
		.click();
	await button(page, 'Fahrzeug verlassen').click();
	await expect(sheetTitle(page, '„Familienkombi“ verlassen?')).toBeVisible();
	await checkPage(page);
	await button(sheet(page), 'Abbrechen').click();
	await expect(sheet(page)).toBeHidden();
	await button(page, 'Fahrzeug verlassen').click();
	await button(sheet(page), 'Fahrzeug verlassen').click();
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
	await expect(page.getByText('Du hast „Familienkombi“ verlassen.', { exact: true })).toBeVisible();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	await expect(toast(page)).not.toContainText('ist weg');
	expect((await call(page, 'GET', '/me')).json.default_vehicle_id).toBeNull();

	// Handing over: a block of its own, asked once more, with the step-up.
	await openKombi(page, mia);
	expect(
		(await call(page, 'POST', `/vehicles/${kombi}/members`, { user_id: jonas.id, role: 'member' }))
			.status
	).toBe(201);
	await page.reload();
	await memberRow(page, 'Jonas Example').click();
	await expect(
		sheet(page).getByText('Du bleibst als Mitglied dabei.', { exact: false })
	).toBeVisible();
	await button(page, 'An Jonas Example übertragen').click();
	await expect(sheetTitle(page, 'An Jonas Example übertragen?')).toBeVisible();
	await checkPage(page);
	await askForStepUp(page, 'POST', /\/transfer$/);
	await button(page, 'Jetzt übertragen').click();
	await confirmPassword(page, mia);
	await expect(sheet(page)).toBeHidden();
	await expect(toast(page)).toContainText('„Familienkombi“ gehört jetzt Jonas Example.');
	await expectPeople(page, ['Jonas Example|Besitzer', 'Mia Example (du)|Mitglied']);
	await expect(button(page, 'Fahrzeug löschen')).toHaveCount(0);
	await checkPage(page);

	// And back, for the next tests.
	await openKombi(page, jonas);
	expect(
		(await call(page, 'POST', `/vehicles/${kombi}/transfer`, { user_id: mia.id })).status
	).toBe(200);
	expect((await call(page, 'POST', `/vehicles/${kombi}/leave`)).status).toBe(204);
});

/** The link on the screen, after "create". */
async function createLink(page: Page, as: 'Mitglied' | 'Nur lesen'): Promise<URL> {
	await button(page, 'Link erstellen').click();
	await expect(sheetTitle(page, 'Link erstellen')).toBeVisible();
	await role(page, as);
	await button(sheet(page), 'Link erstellen').click();
	await expect(sheetTitle(page, 'Link zum Teilen')).toBeVisible();
	return new URL(await field(page, 'Link').inputValue());
}

/** No trace of the token where the browser or the app keeps something. */
async function expectNoTrace(page: Page, token: string): Promise<void> {
	const kept = await page.evaluate(() =>
		JSON.stringify([
			location.href,
			document.referrer,
			history.state,
			{ ...sessionStorage },
			{ ...localStorage }
		])
	);
	expect(kept).not.toContain(token);
}

test('a link: made, copied, revoked, accepted by someone signed in, refused in words', async ({
	page,
	context,
	browserName,
	guard
}) => {
	test.setTimeout(180_000);
	guard.allowFailedLoad(/^\/api\/v1\/invitations\/(check|join)$/, /\/invitations$/);
	await roomFor(9);
	if (browserName === 'chromium')
		await context.grantPermissions(['clipboard-read', 'clipboard-write']);
	await openKombi(page, mia);
	await button(page, 'Link erstellen').click();
	await checkPage(page);
	await page.goBack();
	await askForStepUp(page, 'POST', /\/invitations$/);
	await button(page, 'Link erstellen').click();
	await role(page, 'Nur lesen');
	await button(sheet(page), 'Link erstellen').click();
	await confirmPassword(page, mia);
	await expect(sheetTitle(page, 'Link zum Teilen')).toBeVisible();
	const first = new URL(await field(page, 'Link').inputValue());
	expect(first.pathname).toBe('/invite');
	expect(first.hash).toMatch(/^#[A-Za-z0-9_-]{43}$/);
	await expect(sheet(page).getByRole('img', { name: /^QR-Code mit dem Link/ })).toBeVisible();
	await expect(sheet(page).locator('.pill')).toHaveText('Nur lesen');
	await expect(sheet(page).getByRole('listitem')).toHaveCount(1);
	await checkPage(page);
	await button(page, 'Kopieren').click();
	if (browserName === 'chromium') {
		await expect(button(page, 'Kopiert')).toBeVisible();
		expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(first.href);
	}

	// Closed, it is not shown again; revoked, it no longer works.
	await page.keyboard.press('Escape');
	await expect(sheet(page)).toBeHidden();
	const second = await createLink(page, 'Mitglied');
	await expect(sheet(page).getByRole('listitem')).toHaveCount(2);
	await page.getByRole('button', { name: /^Widerrufen: Nur lesen, gilt bis/ }).click();
	await expect(sheet(page).getByRole('listitem')).toHaveCount(1);
	await expect(sheetTitle(page, 'Link zum Teilen')).toBeVisible();

	// The owner opens the own link.
	await page.goto(`/invite${second.hash}`);
	await expect(page.getByText('Mia Example teilt ein Fahrzeug mit dir:')).toBeVisible();
	await button(page, 'Annehmen').click();
	await expect(page.getByText('Das ist dein eigenes Fahrzeug.', { exact: false })).toBeVisible();
	await page.getByRole('link', { name: 'Zum Fahrzeug', exact: true }).click();
	await expect(pageTitle(page, 'Familienkombi')).toBeVisible();

	await become(page, lea);
	await page.goto(`/invite${first.hash}`);
	await expect(page.getByText('Diese Einladung gilt nicht (mehr)', { exact: false })).toBeVisible();
	await page.goto('/more');
	await page.goto(`/invite${second.hash}`);
	await expect(page.getByRole('heading', { level: 2, name: 'Familienkombi' })).toBeVisible();
	await expect(page.locator('.pill')).toHaveText('Mitglied');
	await expect(page.getByText('Angemeldet als Lea Muster (@lea).')).toBeVisible();
	await expect(page).toHaveURL(/\/invite$/);
	await expectNoTrace(page, second.hash.slice(1));
	await checkPage(page);
	await button(page, 'Annehmen').click();
	await expect(pageTitle(page, 'Familienkombi')).toBeVisible();
	await expect(toast(page)).toContainText('„Familienkombi“ ist jetzt bei deinen Fahrzeugen.');
	await expectPeople(page, ['Mia Example|Besitzer', 'Lea Muster (du)|Mitglied']);

	// Used up: for someone else like any other dead link.
	await become(page, otherLea);
	await page.goto(`/invite${second.hash}`);
	await expect(page.getByText('Diese Einladung gilt nicht (mehr)', { exact: false })).toBeVisible();
	await checkPage(page);

	// A link does not change a role: Lea has access already.
	await openKombi(page, mia);
	const third = await createLink(page, 'Nur lesen');
	await become(page, lea);
	await page.goto(`/invite${third.hash}`);
	await button(page, 'Annehmen').click();
	await expect(
		page.getByText('Du hast schon Zugriff auf dieses Fahrzeug.', { exact: false })
	).toBeVisible();
	await checkPage(page);
	await page.getByRole('link', { name: 'Zum Fahrzeug', exact: true }).click();
	await expectPeople(page, ['Mia Example|Besitzer', 'Lea Muster (du)|Mitglied']);
});

test('a link opened signed out: password and code first, then accept', async ({ page }) => {
	test.setTimeout(150_000);
	await roomFor(8);
	// The second Lea signs in with two factors.
	await become(page, otherLea);
	const setup = await call(page, 'POST', '/me/totp/setup');
	const secret = secretOf(setup.json.otpauth_uri);
	const step = nowStep();
	const on = await call(page, 'POST', '/me/totp/confirm', { code: codeAt(secret, step) });
	expect(on.status).toBe(200);
	await openKombi(page, mia);
	const link = await createLink(page, 'Nur lesen');
	const token = link.hash.slice(1);

	const requested: string[] = [];
	page.on('request', (request) =>
		requested.push(`${request.url()} ${request.headers().referer ?? ''}`)
	);
	await page.context().clearCookies();
	await page.goto(`/invite${link.hash}`);
	await expect(page.getByText('Melde dich an, um es anzunehmen.')).toBeVisible();
	await expect(page.getByText('Dieser Link legt keines an.', { exact: false })).toBeVisible();
	await expect(button(page, 'Konto anlegen')).toHaveCount(0);
	await expectNoTrace(page, token);
	await checkPage(page);
	await button(page, 'Anmelden').click();
	await expect(pageTitle(page, 'Anmelden')).toBeVisible();
	await expect(
		page.getByText('Nach der Anmeldung kannst du das geteilte Fahrzeug annehmen.')
	).toBeVisible();
	await checkPage(page);
	await field(page, 'Benutzername').fill(otherLea.username);
	await field(page, 'Passwort').fill(otherLea.password);
	await button(page, 'Anmelden').click();
	await expect(field(page, 'Code')).toBeVisible();
	await field(page, 'Code').fill(codeAt(secret, nextStep(step)));
	await button(page, 'Anmelden').click();
	await expect(button(page, 'Annehmen')).toBeVisible();
	await expect(page).toHaveURL(/\/invite$/);
	await expectNoTrace(page, token);
	await button(page, 'Annehmen').click();
	await expect(pageTitle(page, 'Familienkombi')).toBeVisible();
	await expect(toast(page)).toContainText('ist jetzt bei deinen Fahrzeugen.');
	expect(requested.join('\n')).not.toContain(token);
	// "Back" does not lead to the used link.
	await page.goBack();
	await expect(button(page, 'Annehmen')).toHaveCount(0);
});

test('200 people, small windows, very large text and the on-screen keyboard', async ({ page }) => {
	test.setTimeout(120_000);
	const size = (text: string) =>
		page.evaluate((value) => (document.documentElement.style.fontSize = value), text);
	// 200 accounts would take 20 minutes to make: the server's first page of them.
	const everyone = Array.from({ length: 50 }, (_, i) => ({
		user_id: `0190f5d4-0000-7000-8000-${String(i).padStart(12, '0')}`,
		display_name: i === 7 ? 'Maximiliane-Alexandra Schlatter-von Hohenstein' : `Person ${i + 1}`,
		username: null
	}));
	await page.route('**/member-candidates*', (route) =>
		route.fulfill({ json: { users: everyone, more: true } })
	);
	const open: [string, () => Promise<void>][] = [
		['add a person', () => button(page, 'Person hinzufügen').click()],
		['create a link', () => button(page, 'Link erstellen').click()],
		['a member', () => memberRow(page, 'Lea Muster').first().click()]
	];
	await openKombi(page, mia);
	for (const [width, height, text] of [
		[320, 568, '100%'],
		[320, 568, '200%']
	] as const) {
		await page.setViewportSize({ width, height });
		await size(text);
		const at = `at ${width}x${height}, text ${text}`;
		await expectNoOverflow(page, `the vehicle's page ${at}`);
		await checkPage(page);
		for (const [what, tap] of open) {
			await tap();
			await expect(sheet(page)).toBeVisible();
			if (what === 'add a person') {
				await expect(sheet(page).locator('.person')).toHaveCount(50);
				await expect(
					sheet(page).getByText('Die ersten 50 Personen.', { exact: false })
				).toBeVisible();
			}
			// The sheet slides in from below the window.
			await expect
				.poll(async () => {
					const box = await sheet(page).boundingBox();
					return box === null ? null : Math.round(box.y + box.height);
				})
				.toBe(height);
			await expectNoOverflow(page, `${what} ${at}`);
			await checkPage(page);
			await page.keyboard.press('Escape');
			await expect(sheet(page)).toBeHidden();
		}
	}
	await size('');

	// The keyboard is open: the search, someone from the list and the button are all within reach above it.
	await page.setViewportSize({ width: 390, height: 844 });
	await button(page, 'Person hinzufügen').click();
	await expect(sheet(page).locator('.person')).toHaveCount(50);
	await page.evaluate(() => {
		const visual = window.visualViewport as VisualViewport;
		Object.defineProperty(visual, 'height', { configurable: true, get: () => 544 });
		visual.dispatchEvent(new Event('resize'));
	});
	const inView = async (what: Locator) => {
		const box = await what.boundingBox();
		return box !== null && box.y >= 0 && box.y + box.height <= 544;
	};
	await expect.poll(() => inView(sheet(page).getByRole('searchbox'))).toBe(true);
	await expect.poll(() => inView(sheet(page).locator('.person').first())).toBe(true);
	await expect.poll(() => inView(button(page, 'Person wählen'))).toBe(true);
});

test.describe('in English', { tag: '@one-size' }, () => {
	test.use({ locale: 'en-GB' });

	test('the same pages', async ({ page }) => {
		await openKombi(page, mia, 'Shared with');
		await expect(page.locator('.sharing > section .pill').first()).toHaveText('Owner');
		await button(page, 'Add a person').click();
		await expect(button(page, 'Choose a person')).toBeVisible();
		await checkPage(page);
		await page.keyboard.press('Escape');
		await button(page, 'Create a link').click();
		await button(sheet(page), 'Create a link').click();
		await expect(sheetTitle(page, 'Link to share')).toBeVisible();
		await checkPage(page);
	});
});
