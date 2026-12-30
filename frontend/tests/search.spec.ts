import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	addForm,
	ask,
	expectHome,
	freshInstance,
	newPassword,
	newUsername,
	openMore,
	signedIn
} from './totp-flow.ts';

/**
 * The search over settings and administration, and the shortcuts. What is found for which words, and by whom, is in
 * src/lib/search/search.test.ts; here it is the way there, on both layouts. The tests run in this order on one fresh database
 * (./dev e2e recreates it before this file runs): the first one signs up.
 */

const dialog = (page: Page) => page.getByRole('dialog', { name: 'Suche', exact: true });
const field = (page: Page) =>
	isDesktop(page)
		? page.getByRole('combobox', { name: 'Suchen oder springen', exact: true })
		: page.getByRole('searchbox', { name: 'Einstellungen durchsuchen', exact: true });
const result = (page: Page, title: string) =>
	isDesktop(page)
		? dialog(page).getByRole('option').filter({ hasText: title }).first()
		: page.getByRole('main').getByRole('button').filter({ hasText: title }).first();

/** With Cmd where the browser says that it runs on a Mac, as "Desktop Safari" does. */
async function shortcut(page: Page, key: 'k' | 'Enter'): Promise<void> {
	const apple = await page.evaluate(() => navigator.userAgent.includes('Mac'));
	await page.keyboard.press(`${apple ? 'Meta' : 'Control'}+${key}`);
}

async function searchFor(page: Page, typed: string): Promise<void> {
	if (isDesktop(page)) await shortcut(page, 'k');
	else await openMore(page);
	await field(page).fill(typed);
}

type Way = [typed: string, title: string, anchor: string];
/** Options that load late, stand on another page on the desktop, or belong to the administration. */
const WAYS: Way[] = [
	['geräte', 'Deine Geräte', 'devices'],
	['2fa', 'Zwei-Faktor-Anmeldung', 'two-factor'],
	['währung', 'Währung für neue Fahrzeuge', 'default-currency'],
	['andere kosten', 'Andere Kosten erfassen', 'costs'],
	['backup', 'Exportieren', 'export-all'],
	['dunkel', 'Darstellung', 'appearance'],
	['logout', 'Abmelden', 'sign-out'],
	['per link', 'Fahrzeuge teilen: Per Link', 'sharing-link']
];
/** On the desktop alone: there it goes quickly, and on the phone they are like one of the others. */
const MORE_WAYS: Way[] = [
	['kennwort', 'Passwort', 'password'],
	['zeitzone', 'Erinnerungen', 'reminders'],
	['push', 'Push-Nachrichten', 'push'],
	['english', 'Sprache', 'language'],
	['handbuch', 'Anleitung', 'help'],
	['einladen', 'Einladungen', 'invite'],
	['smtp', 'Erinnerungen per E-Mail erlauben', 'mail'],
	['openstreetmap', 'Karte', 'map-picture'],
	['name instanz', 'Name der Instanz', 'instance-name']
];

test('the search leads to an option, brings it into view and marks it', async ({ page }) => {
	await freshInstance(page);
	await searchFor(page, 'passwort');
	await expect(result(page, 'Passwort')).toBeVisible();
	await expectNoOverflow(page, 'the results');
	await checkPage(page);
	await field(page).fill('');
	if (isDesktop(page)) await shortcut(page, 'k');

	for (const [typed, title, anchor] of isDesktop(page) ? [...WAYS, ...MORE_WAYS] : WAYS) {
		await test.step(`${typed}: ${title}`, async () => {
			await searchFor(page, typed);
			await result(page, title).click();
			const option = page.locator(`#${anchor}`);
			await expect(option).toHaveAttribute('data-found');
			await expect(option).toBeInViewport();
			await expect
				.poll(() => option.evaluate((it) => it.contains(document.activeElement)))
				.toBe(true);
		});
	}
	// Only for a moment.
	await expect(page.locator('[data-found]')).toHaveCount(0);
});

test('what is no setting is searched for in the history', async ({ page }) => {
	await signedIn(page, newUsername, newPassword);
	await ask(page.context(), '/vehicles', { name: 'Kombi', fuel_type: 'diesel', currency: 'CHF' });
	await page.goto('/');
	// A key pressed before the app is there is lost.
	await expectHome(page);
	await searchFor(page, 'seestrasse');
	await expect(page.getByText('Keine Einstellung gefunden.', { exact: true }).last()).toBeVisible();
	await result(page, 'Im Verlauf suchen').click();
	await expect(page).toHaveURL(/\/history\?q=seestrasse$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Verlauf' })).toBeVisible();
});

test('the shortcuts open the search and save, and can be switched off', async ({ page }) => {
	test.skip(!isDesktop(page), 'keys are for the desktop');
	await signedIn(page, newUsername, newPassword);

	// The same key closes it, and so does Escape.
	await shortcut(page, 'k');
	await expect(field(page)).toBeFocused();
	await expect(dialog(page).getByRole('option')).toHaveCount(5);
	await checkPage(page);
	await shortcut(page, 'k');
	await expect(dialog(page)).toHaveCount(0);
	await shortcut(page, 'k');
	await page.keyboard.press('Escape');
	await expect(dialog(page)).toHaveCount(0);

	// A new fuel stop is the first entry; it is saved from the note.
	await shortcut(page, 'k');
	await page.keyboard.press('Enter');
	const form = addForm(page);
	await expect(form).toBeVisible();
	await form.getByRole('textbox', { name: 'Liter', exact: true }).fill('38.4');
	await form.getByRole('textbox', { name: 'Bezahlter Preis', exact: true }).fill('72.90');
	await form.getByRole('textbox', { name: 'Kilometerstand', exact: true }).fill('10000');
	await form.locator('summary').first().click();
	const note = form.getByRole('textbox', { name: 'Notiz', exact: true });
	await note.fill('Seestrasse');
	await note.press('Enter');
	await expect(form).toBeVisible();

	// The search opens over the form too, and the form stays.
	await shortcut(page, 'k');
	await expect(field(page)).toBeFocused();
	await page.keyboard.press('Escape');
	await expect(note).toBeFocused();
	await shortcut(page, 'Enter');
	await expect(form).toHaveCount(0);
	await expect(page.getByText('Letzter Tankstopp', { exact: true })).toBeVisible();

	// The arrow keys choose; the last one of the empty search is the list of the keys.
	await shortcut(page, 'k');
	await page.keyboard.press('ArrowUp');
	await page.keyboard.press('Enter');
	const keys = page.getByRole('dialog', { name: 'Tastenkürzel', exact: true });
	await expect(keys).toBeVisible();
	await checkPage(page);
	// Not over an open sheet.
	await shortcut(page, 'k');
	await expect(dialog(page)).toHaveCount(0);
	await keys.getByRole('switch', { name: 'Tastenkürzel verwenden', exact: true }).click();
	await expect(keys.getByText('Suche öffnen', { exact: true })).toHaveCount(0);
	await page.keyboard.press('Escape');
	await expect(keys).toHaveCount(0);
	await shortcut(page, 'k');
	await expect(dialog(page)).toHaveCount(0);

	// It stays so on this device; the button in "More" opens the search in any case.
	await page.reload();
	await expectHome(page);
	await shortcut(page, 'k');
	await expect(dialog(page)).toHaveCount(0);
	await openMore(page);
	await page.getByRole('button', { name: 'Suchen', exact: true }).click();
	await expect(field(page)).toBeFocused();
});
