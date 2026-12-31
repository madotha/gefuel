import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	ask,
	expectHome,
	freshInstance,
	newPassword,
	newUsername,
	signedIn,
	useVehicle
} from './totp-flow.ts';

/**
 * The statistics of 0.18.0: kilometres, savings and stations, with their tiles. What they say is in src/lib/stats/*.test.ts, how it is
 * calculated in the API tests (stats.rs, tiles.rs); what every statistic has in common is in stats-pages.spec.ts.
 */

const today = new Date('2026-03-20T12:00:00Z');

/** Date, reading, litres, station, and what makes the amount paid another one than at the pump. */
type Stop = readonly [
	date: string,
	km: number,
	litres: number,
	station: string | null,
	more: Record<string, string>
];
const stops: readonly Stop[] = [
	['2024-12-05', 11800, 42, 'Tankstelle Nord', {}],
	['2025-04-20', 13000, 36, 'Tankstelle Nord', { coupon_per_l: '0.05' }],
	// None in the third quarter: a gap.
	['2025-10-05', 14200, 36, 'Tankstelle Süd', { paid_entry: 'typed', paid_total: '0' }],
	['2026-01-10', 14800, 39, 'Tankstelle Nord', { paid_entry: 'typed', paid_total: '70.50' }],
	['2026-02-20', 15400, 36, null, {}]
];

async function addVehicle(page: Page, name: string): Promise<string> {
	const made = await ask(page.context(), '/vehicles', {
		name,
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	return made.id;
}

const addStop = (page: Page, vehicle: string, [date, km, litres, station, more]: Stop) =>
	ask(page.context(), `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${date}T10:00:00Z`,
		odometer_km: String(km),
		volume_l: String(litres),
		price_entry: 'total',
		pump_total: '70.00',
		...(station ? { station_name: station } : {}),
		...more
	});

const main = (page: Page) => page.getByRole('main');
const card = (page: Page, name: string) => main(page).getByRole('region', { name, exact: true });
const onOverview = (page: Page) =>
	main(page).getByRole('switch', { name: 'Auf der Übersicht zeigen' });

/** Until it is saved: loading the next page would cut the request short. */
async function putOnOverview(page: Page) {
	const saved = page.waitForResponse(
		(answer) => answer.request().method() === 'PATCH' && answer.url().endsWith('/board')
	);
	await onOverview(page).click();
	expect((await saved).ok()).toBe(true);
	await expect(onOverview(page)).toBeChecked();
}

/** axe, nothing wider than the page, and the same with text of twice the size on the phone. */
async function look(page: Page, name: string, tab = 'Übersicht') {
	await expect(
		page.getByRole('navigation').getByRole('link', { name: tab, exact: true })
	).toHaveAttribute('aria-current', /page|true/);
	await checkPage(page);
	await expectNoOverflow(page, name);
	if (isDesktop(page)) return;
	const text = (size: string) =>
		page.evaluate((to) => void (document.documentElement.style.fontSize = to), size);
	await text('200%');
	await expect
		.poll(() => page.evaluate(() => document.documentElement.scrollWidth - innerWidth))
		.toBeLessThanOrEqual(0);
	await checkPage(page);
	await text('');
}

test('kilometres, savings and stations, each with its tile', async ({ page }) => {
	test.setTimeout(240_000);
	await page.clock.setFixedTime(today);
	await freshInstance(page);
	const kombi = await addVehicle(page, 'Kombi');
	for (const stop of stops) await addStop(page, kombi, stop);
	const roller = await addVehicle(page, 'Roller');
	await addStop(page, roller, ['2026-03-01', 3000, 5, null, {}]);
	await page.goto('/');
	await useVehicle(page, 'Kombi');

	// Kilometres: quarters, read with the keyboard; one without a reading is a gap and says so.
	await page.goto('/stats/distance');
	await expect(page.getByRole('heading', { level: 1, name: 'Kilometer' })).toBeVisible();
	await expect(card(page, 'Gefahren')).toContainText(/3.600\s*km/);
	const chart = main(page).getByRole('slider', { name: 'Kilometer pro Quartal', exact: true });
	await page.mouse.move(0, 0);
	await chart.focus();
	await expect(chart).toHaveAttribute('aria-valuetext', /^1\. Quartal 2026 bisher: 1.200\skm$/);
	await page.keyboard.press('ArrowLeft');
	await expect(chart).toHaveAttribute('aria-valuetext', /^4\. Quartal 2025: 1.200\skm$/);
	await page.keyboard.press('ArrowLeft');
	await expect(chart).toHaveAttribute('aria-valuetext', '3. Quartal 2025: nicht bekannt');
	await expect(main(page).getByText(/^Ein Strich heißt nicht 0 km/)).toBeVisible();
	await look(page, 'the kilometres');
	await expect(onOverview(page)).not.toBeChecked();
	await putOnOverview(page);

	// Savings: the discount, the voucher and the rest apart.
	await page.goto('/stats/savings');
	await expect(card(page, 'Gespart')).toContainText(/71[.,]30\s*CHF/);
	await expect(card(page, 'Im Einzelnen')).toContainText(/Durch Gutscheine\s*70[.,]00/);
	await expect(card(page, 'Im Einzelnen')).toContainText(/Durch Rundung und anderes\s*-0[.,]50/);
	await look(page, 'the savings');
	await putOnOverview(page);

	// Stations: the most visited first; what names no station is said.
	await page.goto('/stats/stations');
	const rows = main(page).getByRole('list', { name: 'Meistbesuchte zuerst' }).getByRole('listitem');
	await expect(rows).toHaveCount(2);
	await expect(rows.first()).toContainText('Tankstelle Nord');
	await expect(rows.first()).toContainText('2 Besuche');
	await expect(rows.first()).toContainText(/Zuletzt .* am 10\. Jan\. 2026/);
	await expect(main(page).getByText('1 Tankstopp nennt keine Tankstelle')).toBeVisible();
	await look(page, 'the stations');
	await putOnOverview(page);
	await expect
		.poll(async () => (await ask(page.context(), '/me', undefined, 'GET')).board.tiles.slice(-3))
		.toEqual(['distance', 'savings', 'stations']);

	// A station opens its fuel stops, those before the period too; from there one goes back, or on to the whole history.
	await rows.first().getByRole('link').click();
	await expect(page).toHaveURL(/\/history\?station=[\da-f-]{36}$/);
	await expect(main(page).getByText('Nur: Tankstelle Nord', { exact: true })).toBeVisible();
	await expect(main(page).getByText(/^3 Tankstopps gefunden/)).toBeVisible();
	await expect(main(page).getByText('Tankstelle Süd')).toHaveCount(0);
	await look(page, 'the stops of a station', 'Verlauf');
	await page.goBack();
	await expect(rows).toHaveCount(2);
	await page.goForward();
	await main(page).getByRole('button', { name: 'Alle Tankstopps zeigen' }).click();
	await expect(main(page).getByText(/^Nur: /)).toHaveCount(0);
	const south = main(page).getByRole('link', { name: /5\. Okt\./ });
	await expect(south).toBeVisible();
	// The same from a fuel stop; another vehicle has its whole history.
	await south.click();
	await page.getByRole('link', { name: /Alle Tankstopps hier/ }).click();
	await expect(main(page).getByText('Nur: Tankstelle Süd', { exact: true })).toBeVisible();
	await expect(main(page).getByText(/^1 Tankstopp gefunden/)).toBeVisible();
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText(/^Nur: /)).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
	await useVehicle(page, 'Kombi');

	// The three tiles, and the page behind each.
	for (const [name, text, path] of [
		[/^Gefahrene Kilometer/, /3.600\s*km/, '/stats/distance'],
		[/^Beim Tanken gespart im Jahr 2026/, /-0[.,]50/, '/stats/savings?year=2026'],
		[/^Meistbesuchte Tankstelle/, 'Tankstelle Nord', '/stats/stations']
	] as const) {
		await page.goto('/');
		await expectHome(page);
		const tile = main(page).getByRole('link', { name });
		await expect(tile).toContainText(text);
		await tile.click();
		await expect.poll(() => new URL(page.url()).pathname + new URL(page.url()).search).toBe(path);
	}
	await page.goto('/');
	await expect(main(page).getByRole('link', { name: /^Meistbesuchte/ })).toBeVisible();
	await look(page, 'the overview with the three tiles');
});

test('savings are not offered for a vehicle that never had any', async ({ page }) => {
	test.setTimeout(120_000);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText('Meistbesuchte Tankstelle')).toBeVisible();
	await expect(main(page).getByText(/^Beim Tanken gespart/)).toHaveCount(0);

	const asked = page.waitForResponse(/\/stats\/savings\?/);
	await page.goto('/stats/all');
	await (await asked).finished();
	await expect(main(page).getByRole('link', { name: /^Tankstellen/ })).toBeVisible();
	await expect(main(page).getByRole('link', { name: /^Gespart/ })).toHaveCount(0);

	// Opened all the same: it says why, and offers neither a period nor the tile.
	await page.goto('/stats/savings');
	await expect(main(page).getByRole('heading', { name: 'Hier gibt es noch nichts' })).toBeVisible();
	await expect(page.getByRole('radio')).toHaveCount(0);
	await expect(main(page).getByRole('switch')).toHaveCount(0);
	await checkPage(page);

	await useVehicle(page, 'Kombi');
	await expect(card(page, 'Gespart')).toBeVisible();
	await expect(onOverview(page)).toBeChecked();
	await page.goto('/stats/all');
	await expect(main(page).getByRole('link', { name: /^Gespart/ })).toBeVisible();
});

test.describe('a server of 0.17.0', () => {
	test.use({ serviceWorkers: 'block' });

	test('has neither the pages nor the tiles: the app says so', async ({ page, guard }) => {
		test.setTimeout(120_000);
		guard.allowFailedLoad(/\/stats\/(distance|savings)$/, /\/me\/board$/);
		await page.clock.setFixedTime(today);
		const problem = (status: number, code: string, more = {}) => ({
			status,
			contentType: 'application/problem+json',
			body: JSON.stringify({ type: 'about:blank', title: code, status, code, ...more })
		});
		await page.route(/\/api\/v1\/vehicles\/[\w-]+\/stats\/(distance|savings)\?/, (route) =>
			route.fulfill(problem(404, 'not_found'))
		);
		await page.route(/\/me\/board$/, (route) =>
			route.fulfill(problem(422, 'validation', { errors: [{ field: 'tiles', code: 'unknown' }] }))
		);
		await signedIn(page, newUsername, newPassword);
		await page.goto('/stats/distance');
		await expect(
			main(page).getByText('braucht der Server eine neuere Version von Gefuel')
		).toBeVisible();
		await expect(main(page).getByRole('switch')).toHaveCount(0);
		await checkPage(page);

		await page.goto('/stats/stations');
		await expect(onOverview(page)).toBeChecked();
		await onOverview(page).click();
		await expect(main(page).getByText('Der Server kennt diese Kachel noch nicht')).toBeVisible();
		await expect(onOverview(page)).toBeChecked();
	});
});
