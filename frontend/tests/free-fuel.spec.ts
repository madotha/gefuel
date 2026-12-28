import type { Page } from '@playwright/test';
import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import { addForm, ask, freshInstance } from './totp-flow.ts';

/**
 * Free fuel: 0 as the price. What counts and what does not is tested in the server and in the calculation; here only that the form says
 * so, takes it, and that the history shows no price. One fresh database.
 */
const field = (page: Page, name: string) =>
	addForm(page).getByRole('textbox', { name, exact: true });

test('0 as the price is a free fuel stop, in the form and in the history', async ({ page }) => {
	await freshInstance(page);
	const { id } = await ask(page.context(), '/vehicles', {
		name: 'Polo',
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	await ask(page.context(), '/me', { default_vehicle_id: id }, 'PATCH');
	await page.goto('/');
	await page.getByRole('navigation').getByRole('link', { name: 'Tankstopp erfassen' }).click();
	await field(page, 'Liter').fill('40');
	await field(page, 'Bezahlter Preis').fill('0');
	await expect(
		addForm(page).getByText('Gratis. Die Liter zählen für den Verbrauch.')
	).toBeVisible();
	await field(page, 'Kilometerstand').fill('12345');
	await checkPage(page);
	await addForm(page).getByRole('button', { name: 'Speichern', exact: true }).click();
	await expect(addForm(page)).toHaveCount(0);
	await expect(page.getByText('Gespeichert: Gratis.')).toBeVisible();

	await page.goto('/history');
	const row = isDesktop(page)
		? page.locator('tr.stop')
		: page.getByRole('main').locator('a[href^="/history/"]');
	await expect(row).toHaveCount(1);
	await expect(row).toContainText('Gratis');
	// No amount and no price per litre; "40.00 L" may stand there.
	await expect(row).not.toContainText(/(^|\s)0[.,]00/);
	await checkPage(page);
});
