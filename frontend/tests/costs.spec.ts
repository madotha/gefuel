import type { Page } from '@playwright/test';
import { swipe } from './finger.ts';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { addForm, ask, freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/**
 * Costs besides fuel: the form with its switch, the history with both kinds, and who does not want them. The tests run in this order
 * on one fresh database. The rules of the form are in form.test.ts, the numbers of the page "Costs" in stats.spec.ts.
 */

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const choose = (page: Page, name: string) =>
	page.getByRole('radio', { name, exact: true }).check({ force: true });
/** Of the history: the years have a choice called "Alle", too. */
const show = (page: Page, name: string) =>
	page
		.getByRole('group', { name: 'Was der Verlauf zeigt' })
		.getByRole('radio', { name, exact: true })
		.check({ force: true });
const save = (page: Page) => page.locator('.footer button[type=submit]');
const message = (page: Page) => page.locator('.messages').getByRole('status').first();
const entries = (page: Page) =>
	page.getByRole('main').locator(isDesktop(page) ? 'tr.stop' : 'ul.card > li');
const link = (page: Page, i: number) => entries(page).nth(i).getByRole('link');
const add = (page: Page) =>
	page.getByRole('navigation').getByRole('link', { name: 'Tankstopp erfassen', exact: true });

async function open(page: Page, path: string): Promise<void> {
	await signedIn(page, newUsername, newPassword);
	await page.goto(path);
}

test('a fuel stop needs no extra tap, and a cost needs an amount and a kind', async ({ page }) => {
	test.setTimeout(150_000);
	await freshInstance(page);
	await ask(page.context(), '/vehicles', { name: 'Kombi', fuel_type: 'diesel', currency: 'CHF' });
	await page.goto('/history');

	// One tap: the form for a stop, ready to type the litres.
	await add(page).click();
	const form = addForm(page);
	await expect(form.getByLabel('Liter', { exact: true })).toBeFocused();
	await expect(form.getByRole('radio', { name: 'Tankstopp', exact: true })).toBeChecked();
	await page.keyboard.type('40');
	await form
		.getByLabel('Bezahlter Preis', { exact: true })
		.and(page.locator('input:not([type=radio])'))
		.fill('72');
	await form.getByLabel('Kilometerstand', { exact: true }).fill('70512');
	await save(page).click();
	await expect(message(page)).toContainText('Gespeichert');

	await page.goto('/history');
	await expect(entries(page)).toHaveCount(1);
	// Nothing to choose between yet.
	await expect(page.getByRole('radio', { name: 'Tanken', exact: true })).toHaveCount(0);
	await add(page).click();
	await choose(page, 'Kosten');
	const costs = page.getByRole('dialog', { name: 'Neue Kosten' });
	await expect(costs.getByLabel('Betrag', { exact: true })).toBeVisible();
	await checkPage(page);

	// Without a kind it is not saved, and the first of them has the focus.
	const amount = costs.getByLabel('Betrag', { exact: true });
	// Key by key: a group of thousands can be typed, and alone it is asked about.
	await amount.pressSequentially('1.200');
	await save(page).click();
	await expect(costs.getByText('Zu viele Nachkommastellen.')).toBeVisible();
	await amount.fill('340');
	await save(page).click();
	await expect(costs.getByText('Bitte wähle, was es war.')).toBeVisible();
	await expect(costs.getByRole('radio', { name: 'Service', exact: true })).toBeFocused();
	await checkPage(page);

	// The form for a stop is a tap away, and so is what was typed here.
	await choose(page, 'Tankstopp');
	await expect(form.getByLabel('Liter', { exact: true })).toBeVisible();
	await choose(page, 'Kosten');
	await expect(costs.getByLabel('Betrag', { exact: true })).toHaveValue('340');
	await choose(page, 'Teil');
	await costs.getByLabel('Bezeichnung (optional)').fill('Batterie');
	await costs.locator('summary').click();
	await costs.getByLabel('Garantie bis Kilometerstand').fill('30000');
	await costs.getByLabel('Kilometerstand (optional)').fill('70512');
	await save(page).click();
	await expect(costs.getByText('der Stand, bei dem die Garantie endet')).toBeVisible();
	await checkPage(page);
	await costs.getByLabel('Garantie bis Kilometerstand').fill('100000');
	await save(page).click();
	await expect(message(page)).toContainText(/Gespeichert: Batterie, 340[.,]00 CHF/);
	await expect(costs).toHaveCount(0);
	// It stays where it was, and the list has it.
	await expect(page).toHaveURL(/\/history$/);
	await expect(entries(page)).toHaveCount(2);
	await expect(entries(page).first()).toContainText('Batterie');
	await expect(entries(page).first()).toContainText('Teil');
});

test('a cost is read, edited, deleted and brought back', async ({ page }) => {
	await open(page, '/history');
	await link(page, 0).click();
	await expect(page).toHaveURL(/\/history\/cost-[\w-]+$/);
	await expect(page.getByRole('heading', { name: 'Batterie', exact: true })).toBeVisible();
	await expect(page.getByText(/^bis 100.000 km$/)).toBeVisible();
	await checkPage(page);

	await button(page, 'Bearbeiten').click();
	await expect(page.getByRole('heading', { name: 'Kosten bearbeiten' })).toBeVisible();
	await page.getByLabel('Betrag', { exact: true }).fill('355.50');
	await checkPage(page);
	await save(page).click();
	await expect(message(page)).toContainText(/Gespeichert: Batterie, 355[.,]50 CHF/);
	await expect(page.locator('.hero').filter({ hasText: /355[.,]50/ })).toBeVisible();

	// Its own address, opened anew.
	await page.reload();
	await expect(page.locator('.hero').filter({ hasText: /355[.,]50/ })).toBeVisible();
	await button(page, 'Löschen').click();
	await expect(message(page)).toContainText(/Kosten vom .* gelöscht/);
	await expect(page).toHaveURL(/\/history$/);
	await expect(entries(page)).toHaveCount(1);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('Die Kosten sind wieder da.');
	await expect(entries(page)).toHaveCount(2);

	if (isDesktop(page)) return;
	// "Back" leads to where it was opened; only an address that was opened directly has the history above it.
	await page.goto('/costs/parts');
	await page.getByRole('main').getByRole('link').filter({ hasText: 'Batterie' }).click();
	await expect(page).toHaveURL(/\/history\/cost-[\w-]+$/);
	await button(page, 'Zurück').click();
	await expect(page).toHaveURL(/\/costs\/parts$/);
	await page.goForward();
	await expect(page).toHaveURL(/\/history\/cost-[\w-]+$/);
	await page.reload();
	await button(page, 'Zurück').click();
	await expect(page).toHaveURL(/\/history$/);
	await swipe(link(page, 0), -160);
	await button(page, 'Löschen').click();
	await expect(message(page)).toContainText(/Kosten vom .* gelöscht/);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(entries(page)).toHaveCount(2);
});

test('the filter, and a selection of both kinds of which one request fails', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/\/costs\/batch$/);
	await open(page, '/history');
	await expect(entries(page)).toHaveCount(2);
	await expect(page.getByText(/Tanken 72[.,]00 · Kosten 355[.,]50/)).toBeVisible();
	await expectNoOverflow(page, 'the history with costs');
	await checkPage(page);

	await show(page, 'Tanken');
	await expect(entries(page)).toHaveCount(1);
	await expect(entries(page)).toContainText('40.00');
	await show(page, 'Kosten');
	await expect(entries(page)).toContainText('Batterie');
	await expect(entries(page)).toHaveCount(1);
	// Remembered on this device.
	await page.reload();
	await expect(page.getByRole('radio', { name: 'Kosten', exact: true })).toBeChecked();
	await expect(entries(page)).toHaveCount(1);
	await checkPage(page);
	await show(page, 'Alle');
	await expect(entries(page)).toHaveCount(2);

	if (isDesktop(page)) {
		await page.getByRole('checkbox', { name: 'Alle geladenen Einträge auswählen' }).check();
	} else {
		await button(page, 'Auswählen').click();
		await button(page, 'Alle auswählen').click();
	}
	const actions = page.getByRole('toolbar', { name: 'Auswahl' });
	await expect(page.locator('.bar.glass')).toContainText(/40[.,]00 L · 427[.,]50 CHF/);
	// A cost has no station.
	await expect(actions.getByRole('button', { name: /^Tankstelle setzen/ })).toHaveCount(0);
	await checkPage(page);

	// The stops go, the request for the costs fails: both are said, and the cost stays selected.
	await page.route('**/costs/batch', (route) =>
		route.fulfill({ status: 500, json: { code: 'internal' } })
	);
	await actions.getByRole('button', { name: /^Löschen/ }).click();
	const report = page.locator('.messages');
	await expect(report).toContainText('1 von 2 Einträgen gelöscht');
	await expect(report).toContainText('1 nicht bearbeitet');
	await expect(report).toContainText('(Teil)');
	await expect(entries(page)).toHaveCount(1);
	await expect(page.locator('.bar.glass')).toContainText('1 ausgewählt');
	await page.unroute('**/costs/batch');
	await report.getByRole('button', { name: 'Rückgängig' }).click();
	await expect(entries(page)).toHaveCount(2);

	// Now both, and both back.
	if (isDesktop(page))
		await page.getByRole('checkbox', { name: 'Alle geladenen Einträge auswählen' }).check();
	else await button(page, 'Alle auswählen').click();
	await expect(page.locator('.bar.glass')).toContainText('2 ausgewählt');
	await actions.getByRole('button', { name: /^Löschen/ }).click();
	await expect(message(page)).toContainText('2 Einträge gelöscht.');
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('2 Einträge wiederhergestellt.');
	await expect(entries(page)).toHaveCount(2);
});

test('without an answer nothing typed is lost, and nothing is saved twice', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/\/costs$/);
	await open(page, '/history');
	await expect(entries(page)).toHaveCount(2);
	await page.goto('/add?kind=cost');
	const costs = page.getByRole('dialog', { name: 'Neue Kosten' });
	await costs.getByLabel('Betrag', { exact: true }).fill('12');
	await choose(page, 'Parken');
	// The request arrives, its answer does not.
	await page.route('**/costs', async (route) => {
		await route.fetch();
		await route.abort();
	});
	await save(page).click();
	await expect(costs.getByRole('alert')).toContainText('Kosten brauchen eine Verbindung.');
	await page.unroute('**/costs');
	// The app was closed meanwhile.
	await page.goto('/add?kind=cost');
	await expect(costs.getByText(/^Nicht bestätigte Eingaben/)).toBeVisible();
	await expect(costs.getByLabel('Betrag', { exact: true })).toHaveValue('12');
	await save(page).click();
	await expect(message(page)).toContainText(/Gespeichert: Parken, 12[.,]00 CHF/);
	await page.goto('/history');
	await expect(entries(page)).toHaveCount(3);
});

test('left open over midnight, a new cost is of today; a date that was typed stays', async ({
	page
}) => {
	await page.clock.install();
	await open(page, '/add?kind=cost');
	const costs = page.getByRole('dialog', { name: 'Neue Kosten' });
	const date = costs.getByLabel('Datum', { exact: true });
	const comeBack = () => page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
	await costs.getByLabel('Betrag', { exact: true }).fill('12');
	const opened = await date.inputValue();
	await page.clock.fastForward('24:00:00');
	await comeBack();
	await expect(date).not.toHaveValue(opened);
	await date.fill(opened);
	await comeBack();
	await expect(costs.getByLabel('Betrag', { exact: true })).toHaveValue('12');
	await expect(date).toHaveValue(opened);
	await button(page, 'Abbrechen').click();
	await button(page, 'Verwerfen').click();
	await expect(costs).toHaveCount(0);
});

test('whoever wants fuel only switches costs off; what is there stays', async ({ page }) => {
	await open(page, isDesktop(page) ? '/settings/fields' : '/settings');
	const own = page.getByRole('switch', { name: 'Andere Kosten erfassen' });
	await expect(own).toBeChecked();
	await own.click();
	// Shown at once; saved when it says so.
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(own).not.toBeChecked();
	await page.goto('/history');
	await expect(entries(page)).toHaveCount(3);
	await add(page).click();
	await expect(addForm(page).getByLabel('Liter', { exact: true })).toBeVisible();
	await expect(addForm(page).getByRole('radio', { name: 'Tankstopp', exact: true })).toHaveCount(0);

	// The admin's switch, for everybody: then there is nothing left to choose in one's own settings.
	await page.goto('/admin/features');
	const all = page.getByRole('switch', { name: 'Andere Kosten als Tanken' });
	await expect(all).toBeEnabled();
	await expect(all).toBeChecked();
	await checkPage(page);
	await all.click();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await expect(all).not.toBeChecked();
	await page.goto(isDesktop(page) ? '/settings/fields' : '/settings');
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
	await expect(own).toHaveCount(0);
});
