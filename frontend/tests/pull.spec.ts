import type { Page } from '@playwright/test';
import { expect, isDesktop, test } from './fixtures.ts';
import { ask, freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/**
 * Pulling the page down loads it again, in the installed app only. The fingers are events made here: what an iPhone does itself with the
 * page meanwhile is not in here. When a pull counts: src/lib/motion/refresh.test.ts. The tests run in this order on one fresh database.
 */
const installed = (page: Page) =>
	page.addInitScript(() => Object.defineProperty(navigator, 'standalone', { value: true }));
const mark = (page: Page) => page.locator('[data-pull-refresh]');

/** A finger at the top of the page that goes down by `way` px and stays there. */
async function pull(page: Page, way: number): Promise<void> {
	await page
		.locator('main h1')
		.first()
		.evaluate((element, down) => {
			const send = (type: string, y: number) =>
				element.dispatchEvent(
					Object.assign(new Event(type, { bubbles: true }), {
						touches: [{ clientX: 100, clientY: 40 + y }]
					})
				);
			send('touchstart', 0);
			send('touchmove', down / 2);
			send('touchmove', down);
		}, way);
}
const letGo = (page: Page) =>
	page
		.locator('main h1')
		.first()
		.evaluate((element) =>
			element.dispatchEvent(
				Object.assign(new Event('touchend', { bubbles: true }), { touches: [] })
			)
		);

let vehicle = '';
const log = (page: Page, day: string) =>
	ask(page.context(), `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${day}T12:00:00+01:00`,
		odometer_km: null,
		volume_l: '30',
		price_entry: 'total',
		pump_total: '60.00'
	});

test('a pull shows what another device has added, a short one does nothing', async ({ page }) => {
	await installed(page);
	await freshInstance(page);
	const made = await ask(page.context(), '/vehicles', {
		name: 'Polo',
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	vehicle = made.id;
	await ask(page.context(), '/me', { default_vehicle_id: vehicle }, 'PATCH');
	await log(page, '2026-01-05');
	await page.goto('/history');
	const rows = isDesktop(page)
		? page.locator('tr.stop')
		: page.getByRole('main').locator('a[href^="/history/"]');
	await expect(rows).toHaveCount(1);

	await log(page, '2026-01-09');
	await pull(page, 60);
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'pulled');
	await letGo(page);
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'rest');
	await expect(rows).toHaveCount(1);

	await pull(page, 200);
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'full');
	await expect(mark(page)).toBeInViewport();
	await letGo(page);
	await expect(rows).toHaveCount(2);
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'rest');
	await expect(mark(page)).toBeHidden();
});

test('what is typed stays, and nothing is pulled under an open sheet', async ({ page }) => {
	await installed(page);
	await signedIn(page, newUsername, newPassword);
	await page.goto('/settings');
	const name = page.getByLabel('Anzeigename', { exact: true });
	await expect(name).toBeVisible();
	await name.fill('Noch nicht gespeichert');
	await name.blur();
	const again = page.waitForResponse((answer) => answer.url().endsWith('/api/v1/me'));
	await pull(page, 200);
	await letGo(page);
	await again;
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'rest');
	await expect(name).toHaveValue('Noch nicht gespeichert');

	await page.goto('/');
	await page.getByRole('link', { name: 'Tankstopp erfassen', exact: true }).first().click();
	await expect(page.locator('dialog[open]')).toBeVisible();
	await pull(page, 200);
	await expect(mark(page)).toHaveAttribute('data-pull-refresh', 'rest');
});

test('in a browser the gesture is the browser’s own', async ({ page }) => {
	await signedIn(page, newUsername, newPassword);
	await expect(mark(page)).toHaveCount(0);
});
