import type { Browser, BrowserContext, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, newDevice, test } from './fixtures.ts';
import { usedStrict } from './limits.ts';
import { ask, freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/**
 * Dates that come due, contracts and the inbox. The tests run in this order on one fresh database. What is due when, which stage a reminder has
 * and who may know of a plan are tested in the backend; the rules of the forms and the words in src/lib/plans and src/lib/inbox.
 */

const mia = { username: 'mia', display_name: 'Mia', password: 'ein langes Passwort 1' };

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const message = (page: Page) => page.locator('.messages').getByRole('status').first();
const save = (page: Page) => page.locator('dialog[open] .footer button[type=submit]');
/** A row of a list of plans. */
const row = (page: Page, name: string) =>
	page.getByRole('main').getByRole('button').filter({ hasText: name });

/** So many days from today, as the browser counts them. */
function inDays(days: number): string {
	const day = new Date();
	day.setDate(day.getDate() + days);
	const two = (n: number) => String(n).padStart(2, '0');
	return `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;
}

/** Mia, on a device of her own. */
async function miasPage(browser: Browser): Promise<{ page: Page; context: BrowserContext }> {
	const context = await newDevice(browser);
	const page = await context.newPage();
	await signedIn(page, mia.username, mia.password);
	return { page, context };
}

test('the number on the bell goes away once the inbox was seen', async ({ page, browser }) => {
	test.setTimeout(150_000);
	await freshInstance(page);
	const admin = page.context();
	const kombi = await ask(admin, '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'EUR'
	});
	// Nothing was said yet: a bell without a number.
	await page.goto('/');
	const bell = (on: Page, name: string) =>
		isDesktop(on)
			? on.getByRole('navigation').getByRole('button', { name, exact: true })
			: on.getByRole('main').getByRole('link', { name, exact: true });
	await expect(bell(page, 'Mitteilungen')).toBeVisible();

	// Mia joins, and the vehicle is shared with her: that is told.
	const settings = { instance_name: 'Gefuel', default_language: 'de', default_currency: 'EUR' };
	const sharing = { ...settings, map_picture: 'none', share_from_list: true };
	await ask(admin, '/admin/instance', sharing, 'PUT');
	const { link } = await ask(admin, '/invitations', { note: null });
	const theirs = await newDevice(browser);
	usedStrict(1);
	const { id } = await ask(theirs, '/invitations/accept', {
		token: new URL(link).hash.slice(1),
		...mia
	});
	await ask(admin, `/vehicles/${kombi.id}/members`, { user_id: id, role: 'member' });

	const phone = await theirs.newPage();
	await phone.goto('/');
	await bell(phone, 'Mitteilungen, 1 ungelesen').click();
	const inbox = isDesktop(phone)
		? phone.getByRole('dialog', { name: 'Mitteilungen', exact: true })
		: phone.getByRole('main');
	await expect(inbox.getByRole('heading', { name: 'Neu', exact: true })).toBeVisible();
	await expect(inbox.getByRole('link', { name: 'Du hast Zugriff auf „Kombi“' })).toBeVisible();
	await expectNoOverflow(phone, 'the inbox');
	await checkPage(phone);

	// Read by being seen: leaving it is enough.
	const seen = phone.waitForResponse((answer) => answer.url().endsWith('/api/v1/inbox/seen'));
	await button(phone, isDesktop(phone) ? 'Schließen' : 'Zurück').click();
	// The number goes at once; the server has to know it, too, before the page is loaded anew.
	expect((await seen).status()).toBe(200);
	await expect(bell(phone, 'Mitteilungen')).toBeVisible();
	await phone.reload();
	await expect(phone.getByRole('heading', { level: 1, name: 'Übersicht' })).toBeVisible();
	await bell(phone, 'Mitteilungen').click();
	await expect(inbox.getByRole('heading', { name: 'Früher', exact: true })).toBeVisible();
	await expect(inbox.getByRole('heading', { name: 'Neu', exact: true })).toHaveCount(0);
	// To what it is about, and "Back" to the inbox: on the desktop beside the page it was opened on.
	await inbox.getByRole('link', { name: 'Du hast Zugriff auf „Kombi“' }).click();
	await expect(phone).toHaveURL(/\/vehicles\/[\w-]+$/);
	await button(phone, 'Zurück').click();
	await expect(phone).toHaveURL(isDesktop(phone) ? /\/$/ : /\/inbox$/);
	await expect(inbox.getByRole('heading', { name: 'Früher', exact: true })).toBeVisible();
	await theirs.close();
});

test('a date is done with a cost, and the undo opens it again', async ({ page }) => {
	await signedIn(page, newUsername, newPassword);
	await page.goto('/costs');
	// The obvious way to the first one.
	await button(page, 'Termin').click();
	const form = page.getByRole('dialog', { name: 'Neuer Termin' });
	await save(page).click();
	await expect(form.getByText('Bitte ein Datum oder einen Kilometerstand angeben.')).toBeVisible();
	await form.getByRole('radio', { name: 'Prüfung', exact: true }).check({ force: true });
	await form.getByLabel('Datum', { exact: true }).fill(inDays(10));
	await form.getByLabel('Wiederholen alle', { exact: true }).fill('24');
	await checkPage(page);
	await save(page).click();
	await expect(message(page)).toContainText('Gespeichert: Prüfung.');
	await expect(form).toHaveCount(0);
	await expect(row(page, 'Prüfung')).toContainText('in 10 Tagen');
	await expectNoOverflow(page, 'the page “Costs” with a date');
	await checkPage(page);

	// Inside its lead time, so it is on the overview, too.
	await page.goto('/');
	await row(page, 'Prüfung').click();
	const sheet = page.getByRole('dialog', { name: 'Prüfung', exact: true });
	await expect(sheet.getByText('alle 2 Jahre', { exact: true })).toBeVisible();
	await checkPage(page);
	await sheet.getByRole('button', { name: 'Erledigt, Kosten eintragen' }).click();
	const cost = page.getByRole('dialog', { name: 'Neue Kosten' });
	await expect(cost.getByRole('radio', { name: 'Prüfung', exact: true })).toBeChecked();
	await expect(cost.getByRole('switch', { name: /^Prüfung \(/ })).toBeChecked();
	await cost.getByLabel('Betrag', { exact: true }).fill('62');
	await checkPage(page);
	await save(page).click();
	await expect(message(page)).toContainText('Erledigt: Prüfung. Nächster Termin:');
	await expect(cost).toHaveCount(0);
	await expect(row(page, 'Prüfung')).toHaveCount(0);

	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('Wieder offen.');
	await expect(row(page, 'Prüfung')).toContainText('in 10 Tagen');
	const loaded = page.waitForResponse(/\/api\/v1\/vehicles\/[\w-]+\/history(\?|$)/);
	await page.goto('/history');
	expect((await (await loaded).json()).entries).toEqual([]);
});

test('done, but the answer gets lost: tried again it is done once', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/costs$/);
	await signedIn(page, newUsername, newPassword);
	const read = (path: string) => ask(page.context(), path, undefined, 'GET');
	const [vehicle] = await read('/vehicles');
	const plans = `/vehicles/${vehicle.id}/plans`;
	const once = { kind: 'task', category: 'wash', title: 'Wachsen', due_date: inDays(3) };
	const monthly = { ...once, category: 'other', title: 'Kette', repeat_months: 1 };
	await ask(page.context(), plans, once);
	const { id } = await ask(page.context(), plans, monthly);
	const loseAnswer = () =>
		page.route('**/costs', async (route) => {
			await route.fetch();
			await route.abort();
		});
	const plan = () => read(`${plans}/${id}`);
	const titles = async (): Promise<string[]> => {
		const { entries } = await read(`/vehicles/${vehicle.id}/history?kind=costs`);
		return entries.map((entry: { cost: { title: string } }) => entry.cost.title).sort();
	};

	// With a cost. Back in the app the plan is known to be done, by this very cost.
	await page.goto('/costs/plans');
	await row(page, 'Wachsen').click();
	await button(page, 'Erledigt, Kosten eintragen').click();
	const cost = page.getByRole('dialog', { name: 'Neue Kosten' });
	await cost.getByLabel('Betrag', { exact: true }).fill('30');
	await loseAnswer();
	await save(page).click();
	await expect(cost.getByRole('alert')).toContainText('Kosten brauchen eine Verbindung.');
	await page.unroute('**/costs');
	const known = page.waitForResponse((answer) => answer.url().endsWith(plans));
	await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
	expect((await known).status()).toBe(200);
	await save(page).click();
	await expect(cost).toHaveCount(0);
	expect(await titles()).toEqual(['Wachsen']);

	// Without a cost, of a plan that repeats: it has moved on once when it is tapped again.
	await row(page, 'Kette').click();
	const sheet = page.getByRole('dialog', { name: 'Kette', exact: true });
	await loseAnswer();
	await sheet.getByRole('button', { name: 'Erledigt ohne Kosten' }).click();
	await expect(sheet.getByRole('alert')).toBeVisible();
	await page.unroute('**/costs');
	const { due_date } = await plan();
	expect(due_date).not.toBe(monthly.due_date);
	await sheet.getByRole('button', { name: 'Später erinnern' }).click();
	const moved = page.waitForResponse((answer) => answer.url().endsWith(`${plans}/${id}`));
	await page.goBack();
	await moved;
	await sheet.getByRole('button', { name: 'Erledigt ohne Kosten' }).click();
	await expect(message(page)).toContainText('Erledigt: Kette.');
	expect((await plan()).due_date).toBe(due_date);
	expect(await titles()).toEqual(['Kette', 'Wachsen']);
});

test('a contract with its notice deadline, which a member does not see', async ({
	page,
	browser
}) => {
	await signedIn(page, newUsername, newPassword);
	await page.goto('/costs/contracts');
	await button(page, isDesktop(page) ? 'Vertrag' : 'Neuer Vertrag').click();
	const form = page.getByRole('dialog', { name: 'Neuer Vertrag' });
	await form.getByRole('radio', { name: 'Versicherung', exact: true }).check({ force: true });
	await form.getByLabel('Bezeichnung (optional)').fill('Haftpflicht');
	await form.getByLabel('Läuft bis', { exact: true }).fill('2030-12-31');
	await form.getByLabel('Kündigungsfrist', { exact: true }).fill('3');
	// Worked out while typing.
	await expect(form.locator('.footer')).toContainText(/Kündbar bis\s*30\.0?9\.2030/);
	await form.locator('summary').click();
	await expect(form.getByRole('switch', { name: 'Nur für mich sichtbar' })).toBeChecked();
	await checkPage(page);
	await save(page).click();
	await expect(message(page)).toContainText('Gespeichert: Haftpflicht.');
	await expect(row(page, 'Haftpflicht')).toContainText(/kündbar bis 30\. Sept?\.? 2030/);
	await row(page, 'Haftpflicht').click();
	const sheet = page.getByRole('dialog', { name: 'Haftpflicht', exact: true });
	await expect(sheet.getByText('Kündbar bis', { exact: true })).toBeVisible();
	await checkPage(page);

	// Mia sees the vehicle and its other dates, and nothing of the contract.
	const { page: other, context } = await miasPage(browser);
	await other.goto('/costs/plans');
	await expect(row(other, 'Prüfung')).toBeVisible();
	await other.goto('/costs/contracts');
	await expect(other.getByText(/^Versicherung, Leasing, Mitgliedschaft:/)).toBeVisible();
	await expect(other.getByText('Haftpflicht')).toHaveCount(0);
	await context.close();
});
