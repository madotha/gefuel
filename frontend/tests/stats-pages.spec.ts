import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	addForm,
	ask,
	expectHome,
	freshInstance,
	newPassword,
	newUsername,
	signedIn,
	useVehicle
} from './totp-flow.ts';

/**
 * The pages behind the tiles of the overview. What they say is in src/lib/stats/*.test.ts, how it is calculated in the API tests
 * (stats.rs); here is the way there and back, the period in the address, reading a point, and a page without a connection.
 */

const today = new Date('2026-03-20T12:00:00Z');

/** Full tanks, 600 km apart. The last 12 months: 6.0 L/100 km; the 12 before: 7.0. */
const stops = [
	['2024-03-15', 10000, 40],
	['2024-06-10', 10600, 42],
	['2024-09-12', 11200, 42],
	['2024-12-05', 11800, 42],
	['2025-02-01', 12400, 42],
	['2025-04-20', 13000, 36],
	['2025-07-10', 13600, 33],
	['2025-10-05', 14200, 36],
	['2026-01-10', 14800, 39],
	['2026-02-20', 15400, 36]
] as const;

/** Set by the first test, which makes the vehicle. */
let kombiId = '';

const addVehicle = async (page: Page, name: string): Promise<string> =>
	(await ask(page.context(), '/vehicles', { name, fuel_type: 'petrol', currency: 'CHF' })).id;
const addStop = (page: Page, vehicle: string, [date, km, litres]: (typeof stops)[number]) =>
	ask(page.context(), `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${date}T10:00:00Z`,
		odometer_km: String(km),
		volume_l: String(litres),
		price_entry: 'total',
		pump_total: '70.00'
	});

const main = (page: Page) => page.getByRole('main');
const tile = (page: Page) =>
	main(page).getByRole('link', { name: /^Durchschnittlicher Verbrauch/ });
const choose = (page: Page, name: string) =>
	page.getByRole('radio', { name, exact: true }).check({ force: true });
/** The card with the number. */
const number = (page: Page) => main(page).getByRole('region', { name: 'Im Mittel', exact: true });
const chart = (page: Page) => main(page).getByRole('slider', { name: 'Verlauf', exact: true });

test('from the tile to the history behind it, and back', async ({ page }) => {
	test.setTimeout(150_000);
	await page.clock.setFixedTime(today);
	await freshInstance(page);
	const kombi = await addVehicle(page, 'Kombi');
	kombiId = kombi;

	// No stop: what to do, and nothing to choose.
	await page.goto('/stats/consumption');
	await expect(main(page).getByText('Erfasse den ersten Tankstopp für Kombi.')).toBeVisible();
	await expect(page.getByRole('radio', { name: 'Alles', exact: true })).toHaveCount(0);
	await checkPage(page);

	for (const stop of stops) await addStop(page, kombi, stop);
	await page.goto('/');
	await tile(page).click();
	await expect(page).toHaveURL(/\/stats\/consumption$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Verbrauch' })).toBeVisible();
	await expect(
		page.getByRole('navigation').getByRole('link', { name: 'Übersicht', exact: true })
	).toHaveAttribute('aria-current', 'true');
	await expect(number(page)).toContainText(/20\. März 2025 bis heute/);
	await expect(number(page)).toContainText(/6[.,]0\s*L\/100\s*km\s*aus 5 Abschnitten, 3.000 km/);
	await expect(number(page)).toContainText(/12 Monate davor: 7[.,]0\s*1[.,]0 weniger/);

	// A point is read with the keyboard; the pointer has its test on the overview (dashboard.spec.ts).
	// The mouse that opened the page still lies over the chart, and would read it, too.
	await page.mouse.move(0, 0);
	await chart(page).focus();
	await expect(chart(page)).toHaveAttribute(
		'aria-valuetext',
		/^20\. Feb\.: 6[.,]0 Liter pro 100 Kilometer auf 600 Kilometern, Mittel aus drei 6[.,]2$/
	);
	await page.keyboard.press('ArrowLeft');
	await expect(chart(page)).toHaveAttribute('aria-valuetext', /^10\. Jan\.: 6[.,]5 Liter/);
	await expect(page.locator('.reading:visible')).toHaveText(
		/^10\. Jan\. · 6[.,]5 L\/100\skm, 600 km$/
	);

	// The same numbers as a table: open on the desktop, closed on the phone.
	const rows = main(page).getByRole('table').getByRole('row');
	if (!isDesktop(page)) {
		await expect(rows.first()).toBeHidden();
		await page.getByText('Als Tabelle', { exact: true }).click();
	}
	await expect(rows).toHaveCount(6);
	await expect(rows.nth(1)).toHaveText(/20\. Feb\.\s*600\s*36[.,]0\s*6[.,]0\s*6[.,]2/);
	await checkPage(page);
	await expectNoOverflow(page, 'the consumption');
	if (!isDesktop(page)) {
		const text = (size: string) =>
			page.evaluate((to) => void (document.documentElement.style.fontSize = to), size);
		await text('200%');
		// The table may move sideways inside its card, but nothing makes the page wider.
		await expect
			.poll(() => page.evaluate(() => document.documentElement.scrollWidth - innerWidth))
			.toBeLessThanOrEqual(0);
		await checkPage(page);
		await text('');
	}

	// The period stands in the address, also after a reload, and is no step of its own for "Back".
	await choose(page, '3 Monate');
	await expect(page).toHaveURL(/\?period=3m$/);
	await expect(number(page)).toContainText('aus 2 Abschnitten');
	await choose(page, 'Jahr');
	await expect(page).toHaveURL(/\?year=2026$/);
	await expect(number(page)).toContainText('2026 bisher');
	await page.getByLabel('Jahr', { exact: true }).and(page.locator('select')).selectOption('2025');
	await expect(page).toHaveURL(/\?year=2025$/);
	await expect(number(page)).toContainText('aus 4 Abschnitten');
	await page.goBack();
	await expectHome(page);
	await page.goForward();
	await expect(page).toHaveURL(/\?year=2025$/);
	await page.reload();
	await expect(number(page)).toContainText('aus 4 Abschnitten');
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expectHome(page);
});

test('a new stop, another vehicle, and a page without a connection', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);
	await tile(page).click();
	await expect(number(page)).toContainText('aus 5 Abschnitten');

	// Logged over the page: its numbers are asked for again.
	await page
		.getByRole('navigation')
		.getByRole('link', { name: 'Tankstopp erfassen', exact: true })
		.click();
	const form = addForm(page);
	await form.getByLabel('Liter', { exact: true }).fill('36');
	await form
		.getByLabel('Bezahlter Preis', { exact: true })
		.and(page.locator('input:not([type=radio])'))
		.fill('70');
	await form.getByLabel('Kilometerstand', { exact: true }).fill('16000');
	await page.locator('.footer button[type=submit]').click();
	await expect(form).toHaveCount(0);
	// On the phone saving leads to the overview, on the desktop the page stays.
	if (!isDesktop(page)) await tile(page).click();
	await expect(number(page)).toContainText('aus 6 Abschnitten');

	// One full tank is not enough: the page says so, and the tile of the overview opens nothing.
	const roller = await addVehicle(page, 'Roller');
	await addStop(page, roller, stops[9]);
	await page.reload();
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText(/Dafür braucht es zwei volle Tanks/)).toBeVisible();
	await expect(number(page)).toHaveCount(0);
	await checkPage(page);
	await page.getByRole('navigation').getByRole('link', { name: 'Übersicht', exact: true }).click();
	await expect(
		page.getByRole('group', { name: 'Durchschnittlicher Verbrauch', exact: true })
	).toBeVisible();
	await expect(tile(page)).toHaveCount(0);
	await useVehicle(page, 'Kombi');
	await tile(page).click();

	// What was looked at is on the device, with its date; what was not says that it needs a connection.
	await choose(page, '3 Monate');
	await expect(number(page)).toContainText('aus 3 Abschnitten');
	await choose(page, '12 Monate');
	await expect(number(page)).toContainText('aus 6 Abschnitten');
	await page.context().setOffline(true);
	await choose(page, '3 Monate');
	await expect(main(page).getByText(/Stand vom 20\.03\.2026, /)).toBeVisible();
	await expect(number(page)).toContainText('aus 3 Abschnitten');
	await checkPage(page);
	await choose(page, 'Alles');
	await expect(page.getByRole('alert')).toContainText('Die Zahlen konnten nicht geladen werden.');
	await expect(number(page)).toHaveCount(0);
	await page.context().setOffline(false);
	await page.getByRole('button', { name: 'Erneut versuchen', exact: true }).click();
	await expect(number(page)).toContainText('aus 10 Abschnitten');
	await expect(page.getByRole('alert')).toHaveCount(0);
});

/** Requests that match wait until the function that comes back is called. */
async function hold(page: Page, url: RegExp): Promise<() => void> {
	let release = () => {};
	const open = new Promise<void>((done) => (release = done));
	await page.route(url, async (route) => {
		await open;
		await route.fallback();
	});
	return release;
}

test('numbers never stand under another period or another vehicle', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[^/]+\/stats\//);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);
	await useVehicle(page, 'Kombi');
	const years = page.getByLabel('Jahr', { exact: true }).and(page.locator('select'));
	const parts = main(page).locator('.parts');
	const asked = (year: number) =>
		new RegExp(`/api/v1/vehicles/.*/stats/consumption\\?.*year=${year}`);
	await page.goto('/stats/consumption?year=2025');
	await expect(number(page)).toContainText('aus 4 Abschnitten');
	await years.selectOption('2024');
	await expect(number(page)).toContainText('aus 3 Abschnitten');

	// Not reachable: the saved numbers of 2025, with the reason above them.
	await page.route(asked(2025), (route) => route.abort());
	await years.selectOption('2025');
	await expect(main(page).getByText(/Stand vom 20\.03\.2026, /)).toBeVisible();
	await expect(number(page)).toContainText('aus 4 Abschnitten');
	await expect(parts).toHaveAttribute('aria-busy', 'false');

	// Another year that takes its time: the old numbers step back, also while the reason still stands there.
	const release = await hold(page, asked(2024));
	const late = page.waitForResponse(asked(2024));
	await years.selectOption('2024');
	await expect(page).toHaveURL(/\?year=2024$/);
	await expect(main(page).getByText(/Stand vom 20\.03\.2026, /)).toBeVisible();
	await expect(parts).toHaveAttribute('aria-busy', 'true');
	await expect(number(page)).toContainText('aus 4 Abschnitten');

	// Back before the answer came: when it comes it is too late.
	await page.unroute(asked(2025));
	await years.selectOption('2025');
	await expect(main(page).getByText(/Stand vom/)).toHaveCount(0);
	await expect(parts).toHaveAttribute('aria-busy', 'false');
	release();
	await (await late).finished();
	// A request that began after it is answered after it, and then the page is drawn.
	await page.evaluate(async () => {
		await (await fetch('/api/v1/me')).text();
		await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
	});
	await expect(parts).toHaveAttribute('aria-busy', 'false');
	await expect(number(page)).toContainText('aus 4 Abschnitten');

	// The years to choose from are those of the vehicle: none of the other one's while its own are not known.
	await expect(years.locator('option')).toHaveText(['2026', '2025', '2024']);
	const answer = await hold(page, new RegExp(`/api/v1/vehicles/(?!${kombiId})[^/]+/stats/`));
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText('Zahlen werden geladen …')).toBeVisible();
	await expect(years).toHaveCount(0);
	answer();
	await expect(years.locator('option')).toHaveText(['2026', '2025']);
	await useVehicle(page, 'Kombi');
});

test('the pages of fuel costs, fuel stops and price, from their tiles and from the list', async ({
	page
}) => {
	test.setTimeout(180_000);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);
	await useVehicle(page, 'Kombi');
	// One stop where less was paid than the pump asked: the price paid has a line of its own.
	await ask(page.context(), `/vehicles/${kombiId}/fuel-stops`, {
		occurred_at: '2026-03-20T12:00:01Z',
		odometer_km: '16600',
		volume_l: '36',
		price_entry: 'total',
		pump_total: '70.00',
		paid_entry: 'typed',
		paid_total: '66.00'
	});

	for (const [name, path, title, region] of [
		[
			/^Durchschnittliche Kosten für Tanken pro 100 km/,
			'/stats/fuel-costs',
			'Tankkosten',
			'Bezahlt'
		],
		[/^Seit dem Tanken/, '/stats/stops', 'Tankstopps', 'Anzahl'],
		[/^Säulenpreis/, '/stats/price', 'Preis pro Liter', 'Zuletzt an der Säule']
	] as const) {
		await page.goto('/');
		await main(page).getByRole('link', { name }).click();
		await expect(page).toHaveURL(new RegExp(`${path}$`));
		await expect(page.getByRole('heading', { level: 1, name: title })).toBeVisible();
		await expect(
			page.getByRole('navigation').getByRole('link', { name: 'Übersicht', exact: true })
		).toHaveAttribute('aria-current', 'true');
		await expect(main(page).getByRole('region', { name: region, exact: true })).toBeVisible();
		await expect(main(page).getByRole('slider').first()).toBeVisible();
		await checkPage(page);
		await expectNoOverflow(page, path);
		await page.getByRole('button', { name: 'Zurück', exact: true }).click();
		await expectHome(page);
	}

	await expect(
		main(page).getByRole('link', { name: /^Kosten der letzten 30 Tage/ })
	).toHaveAttribute('href', '/stats/fuel-costs');

	// The list of all, from the overview.
	await main(page)
		.getByRole('link', { name: /^Alle Auswertungen/ })
		.click();
	await expect(page).toHaveURL(/\/stats\/all$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Alle Auswertungen' })).toBeVisible();
	// Kombi has saved something, so the savings are offered, too.
	await expect(main(page).getByRole('link')).toHaveCount(7);
	await checkPage(page);
	await main(page)
		.getByRole('link', { name: /^Preis pro Liter/ })
		.click();
	await expect(page).toHaveURL(/\/stats\/price$/);
	await page.getByRole('button', { name: 'Zurück', exact: true }).click();
	await expect(page).toHaveURL(/\/stats\/all$/);
});
