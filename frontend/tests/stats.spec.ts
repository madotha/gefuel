import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep, skipVehicle, useVehicle } from './totp-flow.ts';

/**
 * The statistics page with the numbers per year: cards on the phone, a table on the desktop. How they are calculated is in the
 * API tests (summary.rs, numbers_per_year).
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
	await page.goto('/stats');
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
	await expectNoOverflow(page, 'the years');
	await checkPage(page);

	// Another vehicle has its own.
	await post(page, '/vehicles', { name: 'Roller', fuel_type: 'petrol', currency: 'EUR' });
	await page.reload();
	await useVehicle(page, 'Roller');
	await expect(main.getByText('Kilometer, Verbrauch und Kosten von Roller')).toBeVisible();
	await expect(years).toHaveCount(0);
});
