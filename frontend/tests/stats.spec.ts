import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep, skipVehicle, useVehicle } from './totp-flow.ts';

/**
 * The page "Costs": a year with its parts and months, and the numbers per year, cards on the phone and a table on the desktop. How
 * they are calculated is in the API tests (summary.rs, numbers_per_year; costs.rs, years_with_costs).
 */

async function post(page: Page, path: string, data: unknown): Promise<{ id: string }> {
	const response = await page.request.post(`/api/v1${path}`, {
		data,
		headers: { origin: new URL(page.url()).origin }
	});
	expect(response.status()).toBe(201);
	return response.json();
}

test('the numbers of a vehicle per year', async ({ page }) => {
	await page.clock.setFixedTime(new Date('2026-03-20T12:00:00Z'));
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
	const { id } = await post(page, '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	// The address up to 0.9.0 still leads here.
	await page.goto('/stats');
	await expect(page).toHaveURL(/\/costs$/);
	const main = page.getByRole('main');
	await expect(main.getByText('Kilometer, Verbrauch und Kosten von Kombi')).toBeVisible();
	await expect(main.getByRole('link', { name: 'Tankstopp erfassen' })).toBeVisible();

	for (const [date, km, litres, total] of [
		['2024-12-30', '10000', '40', '72.00'],
		['2025-01-04', '10650', '45.5', '81.90'],
		['2025-11-10', '12400', '105', '1190.50'],
		['2026-02-14', '13100', '42.7', '76.85']
	])
		await post(page, `/vehicles/${id}/fuel-stops`, {
			occurred_at: `${date}T10:00:00Z`,
			odometer_km: km,
			volume_l: litres,
			price_entry: 'total',
			pump_total: total
		});
	await page.reload();
	const wide = isDesktop(page);
	const years = main.getByRole(wide ? 'row' : 'article').filter({ hasText: /20\d\d/ });
	await expect(years).toHaveCount(3);
	const [now, before, first] = [years.nth(0), years.nth(1), years.nth(2)];
	await expect(now).toContainText(/2026\s*bisher/);
	await expect(now).toContainText(/700\s*km/);
	await expect(now).toContainText(/6[.,]1\s*L\/100 km/);
	await expect(now).toContainText('76.85 CHF');
	await expect(before).not.toContainText('bisher');
	await expect(before).toContainText(/2.400\s*km/);
	await expect(before).toContainText(/1.272[.,]40 CHF/);
	// Nothing to measure in the first year: said, and no number.
	await expect(first.getByText('kein Wert')).toHaveCount(3);
	// Fuel alone: the year, its months, and one line that mentions other costs until it is hidden.
	const card = main.getByRole('region', { name: '2026 bisher' });
	await expect(card).toContainText(/76[.,]85 CHF/);
	// January to March, although nothing was paid in two of them.
	await expect(card).toContainText(/Pro Monat im Schnitt\s*25[.,]62 CHF/);
	await expect(main.getByText('Auch Service, Versicherung, Termine?')).toBeVisible();
	// Left open into the next month, it counts that one, too.
	const cameBack = async (day: string) => {
		await page.clock.setFixedTime(new Date(day));
		await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
	};
	await cameBack('2026-04-02T12:00:00Z');
	await expect(card).toContainText(/Pro Monat im Schnitt\s*19[.,]21 CHF/);
	await cameBack('2026-03-20T12:00:00Z');
	await expect(card).toContainText(/Pro Monat im Schnitt\s*25[.,]62 CHF/);
	await expectNoOverflow(page, 'the years');
	await checkPage(page);

	await main.getByRole('button', { name: 'Ausblenden' }).click();
	await expect(main.getByText('Auch Service, Versicherung, Termine?')).toHaveCount(0);

	// The months are read by touch, mouse and keyboard; what is still to come has nothing to read.
	const months = main.getByRole('slider', { name: 'Pro Monat' });
	await expect(months).toHaveAttribute('aria-valuetext', /^März 2026: 0[.,]00 CHF$/);
	await months.focus();
	await page.keyboard.press('ArrowLeft');
	await expect(months).toHaveAttribute('aria-valuetext', /^Februar 2026: 76[.,]85 CHF$/);
	await page.keyboard.press('End');
	await expect(months).toHaveAttribute('aria-valuetext', /^März/);

	// The year stands in the address; it is no step of its own for "Back".
	await main.getByLabel('Jahr', { exact: true }).selectOption('2025');
	await expect(page).toHaveURL(/\/costs\?year=2025$/);
	await expect(main.getByRole('region', { name: '2025', exact: true })).toContainText(
		/1.272[.,]40/
	);

	// With other costs: the parts of the year, and the total first in every year.
	for (const [date, category, amount] of [
		['2026-01-12', 'insurance', '390'],
		['2026-02-16', 'service', '233.15'],
		['2025-10-28', 'tyres', '520']
	])
		await post(page, `/vehicles/${id}/costs`, {
			occurred_at: `${date}T10:00:00Z`,
			category,
			amount
		});
	await page.goto('/costs');
	await expect(card).toContainText(/700[.,]00 CHF/);
	await expect(card).toContainText(
		/Tanken\s*76[.,]85\s*Unterhalt\s*233[.,]15\s*Fixkosten\s*390[.,]00/
	);
	// 700 km in the year are too few for a cost per km; 2025 has enough.
	await expect(card).toContainText('ab 1000 km');
	await expect(now).toContainText(/700[.,]00 CHF/);
	await expect(before).toContainText(/1.792[.,]40 CHF/);
	await expect(before).toContainText(/0[.,]75\s*CHF/);
	await expect(months).toHaveAttribute('aria-valuetext', /^März 2026: 0/);
	await months.focus();
	await page.keyboard.press('ArrowLeft');
	await expect(months).toHaveAttribute(
		'aria-valuetext',
		/^Februar 2026: 310[.,]00 CHF, Tanken 76[.,]85 · Kosten 233[.,]15$/
	);
	await expect(main.getByText('Auch Service, Versicherung, Termine?')).toHaveCount(0);
	await expectNoOverflow(page, 'the costs');
	await checkPage(page);

	// Another vehicle has its own.
	await post(page, '/vehicles', { name: 'Roller', fuel_type: 'petrol', currency: 'EUR' });
	await page.reload();
	await useVehicle(page, 'Roller');
	await expect(main.getByText('Kilometer, Verbrauch und Kosten von Roller')).toBeVisible();
	await expect(years).toHaveCount(0);
});
