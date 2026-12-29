import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	expectHome,
	expectMore,
	firstRunToTotpStep,
	moreList,
	openMore,
	skipVehicle
} from './totp-flow.ts';

/**
 * The page with links to fuel price services. The providers' sites are never loaded: every address is answered by a
 * stub, and a test fails if the app asks another host for anything or sends a referrer. One fresh database.
 */

const outside = 'https://*/**';
const nearby = 'Spritpreise in der Nähe';
const heading = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const country = (page: Page, name: string) =>
	page.getByRole('heading', { level: 2, name, exact: true });
const main = (page: Page) => page.getByRole('main');

/** Answers every request to another host itself and keeps what was asked for. */
async function stubOutside(
	page: Page
): Promise<{ urls: string[]; referrers: (string | undefined)[] }> {
	const seen = { urls: [] as string[], referrers: [] as (string | undefined)[] };
	await page.context().route(outside, (route) => {
		seen.urls.push(route.request().url());
		seen.referrers.push(route.request().headers()['referer']);
		return route.fulfill({ status: 200, contentType: 'text/html', body: '<title>stub</title>' });
	});
	return seen;
}

async function addVehicle(page: Page, name: string, currency: string): Promise<void> {
	const status = await page.evaluate(
		async (body) =>
			(
				await fetch('/api/v1/vehicles', {
					method: 'POST',
					headers: { 'content-type': 'application/json' },
					body: JSON.stringify(body)
				})
			).status,
		{ name, fuel_type: 'petrol', currency }
	);
	expect(status).toBe(201);
}

/** The row of the prices at the end of the overview, by its label in both languages: other rows stand beside it. */
const row = (page: Page) =>
	main(page)
		.locator('a.row.card')
		.filter({ hasText: /Spritpreise in der Nähe|Fuel prices nearby/ });

test('the entries, the country, France without a link, back navigation, both languages', async ({
	page,
	context,
	browserName
}) => {
	test.setTimeout(240_000);
	const seen = await stubOutside(page);
	if (browserName === 'chromium')
		await context.grantPermissions(['clipboard-read', 'clipboard-write']);
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);

	// No vehicle: the row is there and names the service of the browser's region (de-CH: Switzerland).
	await expect(row(page)).toBeVisible();
	await expect(row(page)).toHaveAttribute('href', 'https://benzin.tcs.ch/');
	await expect(row(page)).toHaveAttribute('target', '_blank');
	await expect(row(page)).toHaveAttribute('rel', 'noopener noreferrer');
	await expect(row(page)).toHaveAccessibleName(
		/^Spritpreise in der Nähe TCS Benzinpreis-Radar Öffnen Öffnet die Website des Anbieters im Browser\.$/
	);
	const withoutVehicle = await row(page).boundingBox();
	await checkPage(page);

	// A vehicle with a stop-free dashboard: the row keeps its place and size.
	await addVehicle(page, 'Kombi', 'CHF');
	await page.reload();
	await expect(row(page)).toContainText('TCS Benzinpreis-Radar');
	const withVehicle = await row(page).boundingBox();
	expect(withVehicle?.height).toBe(withoutVehicle?.height);
	await checkPage(page);

	// It opens the provider's page in a new tab, with no referrer.
	const [popup] = await Promise.all([context.waitForEvent('page'), row(page).click()]);
	await popup.waitForLoadState();
	expect(popup.url()).toBe('https://benzin.tcs.ch/');
	await popup.close();
	expect(seen.urls).toEqual(['https://benzin.tcs.ch/']);
	expect(seen.referrers).toEqual([undefined]);

	// "More" names the country; the page says why it was picked.
	await openMore(page);
	const cell = isDesktop(page)
		? moreList(page).getByRole('link', { name: /^Spritpreise/ })
		: page.getByRole('link', { name: new RegExp(`^${nearby}`) });
	await expect(cell).toContainText('Schweiz');
	await cell.click();
	await expect(heading(page, 'Spritpreise')).toBeVisible();
	await expect(country(page, 'Schweiz')).toBeVisible();
	await expect(main(page)).toContainText('Nach der Währung deines Fahrzeugs (CHF)');
	await expect(main(page)).toContainText('1 Dienst');
	const tcs = main(page).getByRole('link', { name: /^TCS Benzinpreis-Radar/ });
	await expect(tcs).toHaveAttribute('rel', 'noopener noreferrer');
	await expect(tcs).toHaveAttribute('target', '_blank');
	await expect(tcs).toHaveAccessibleName(
		/^TCS Benzinpreis-Radar .*Touring Club Schweiz.*\s*Öffnet die Website des Anbieters im Browser\.$/
	);
	await expect(main(page)).toContainText('benzin.tcs.ch');
	await expect(main(page)).toContainText(/geprüft im .*2026/);
	await expect(main(page)).toContainText('Gefuel öffnet nur die Seite des Anbieters');
	await expect(main(page)).toContainText('Gefuel ist mit keinem dieser Anbieter verbunden');
	await checkPage(page);

	// Back leads to "More", the phone's way back too. On the desktop the list stands there in place of the button.
	if (isDesktop(page)) await page.goBack();
	else await page.getByRole('button', { name: 'Mehr', exact: true }).click();
	await expectMore(page);
	await page.goForward();
	await expect(heading(page, 'Spritpreise')).toBeVisible();
	await page.goBack();
	await expectMore(page);
	await cell.click();
	await expect(heading(page, 'Spritpreise')).toBeVisible();

	// Another country goes on top, stays after a reload, and the dashboard row then opens the page.
	await main(page)
		.getByRole('button', { name: /^Deutschland/ })
		.click();
	await expect(country(page, 'Deutschland')).toBeVisible();
	await expect(main(page)).toContainText('Von dir gewählt. Bleibt so auf diesem Gerät.');
	await expect(main(page)).toContainText('3 Dienste');
	for (const name of ['ADAC Kraftstoffpreise', 'Tankerkönig', 'Zugelassene Preisdienste'])
		await expect(main(page).getByRole('link', { name: new RegExp(`^${name}`) })).toHaveAttribute(
			'target',
			'_blank'
		);
	await expect(main(page).getByRole('button', { name: /^Schweiz/ })).toBeVisible();
	await page.reload();
	await expect(country(page, 'Deutschland')).toBeVisible();
	await checkPage(page);
	await page.goto('/');
	await expect(row(page)).toHaveAttribute('href', '/prices');
	await expect(row(page)).not.toHaveAttribute('target', /.*/);
	await expect(row(page)).toContainText('Deutschland');
	expect((await row(page).boundingBox())?.height).toBe(withVehicle?.height);
	await row(page).click();
	await expect(country(page, 'Deutschland')).toBeVisible();

	// France: the address as text with a copy button, no link anywhere, not even hidden.
	await main(page)
		.getByRole('button', { name: /^Frankreich/ })
		.click();
	await expect(country(page, 'Frankreich')).toBeVisible();
	await expect(main(page)).toContainText('prix-carburants.gouv.fr');
	await expect(main(page)).toContainText('vor einem Link zu fragen');
	await expect(main(page).locator('a[target=_blank]')).toHaveCount(0);
	expect(await page.content()).not.toContain('https://www.prix-carburants');
	expect(await page.content()).not.toMatch(/href="[^"]*prix-carburants/);
	await checkPage(page);
	await main(page).getByRole('button', { name: 'Adresse kopieren' }).click();
	await expect(page.getByRole('status').filter({ hasText: 'Adresse kopiert' })).toBeVisible();
	if (browserName === 'chromium')
		expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
			'https://www.prix-carburants.gouv.fr/'
		);
	await page.goto('/');
	await expect(row(page)).toHaveAttribute('href', '/prices');
	await expect(row(page)).toContainText('Frankreich');

	// Liechtenstein has no service yet.
	await row(page).click();
	await main(page)
		.getByRole('button', { name: /^Liechtenstein/ })
		.click();
	await expect(country(page, 'Liechtenstein')).toBeVisible();
	await expect(main(page)).toContainText('Noch kein Dienst bekannt');
	await expect(main(page).locator('a[target=_blank]')).toHaveCount(0);

	// Small screen, big text.
	await main(page)
		.getByRole('button', { name: /^Deutschland/ })
		.click();
	await page.setViewportSize({ width: 320, height: 568 });
	await expectNoOverflow(page, 'prices at 320');
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
	});
	await expectNoOverflow(page, 'prices at 320, text 200%');
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '';
	});
	await page.setViewportSize({ width: 390, height: 844 });

	// English.
	await page.goto('/more');
	await page.getByRole('button', { name: 'English', exact: true }).click();
	await expect(heading(page, 'More')).toBeVisible();
	await page.getByRole('link', { name: /^Fuel prices nearby/ }).click();
	await expect(heading(page, 'Fuel prices')).toBeVisible();
	await expect(country(page, 'Germany')).toBeVisible();
	await expect(main(page)).toContainText('Chosen by you. Stays so on this device.');
	await expect(main(page)).toContainText(/checked .*2026/);
	await expect(
		main(page).getByRole('link', {
			name: /^ADAC Kraftstoffpreise .*ADAC e\.V\..*\s*Opens the provider's website in the browser\.$/
		})
	).toBeVisible();
	await checkPage(page);

	// The administration switches the page off for the instance: neither entry, and the page leads back to "More".
	const switchPage = async (on: boolean) => {
		await page.goto('/admin/features');
		const toggle = page.getByRole('switch', { name: 'Page with links to fuel prices' });
		// Counts at once, like the switches for sharing.
		await expect(toggle).toBeEnabled();
		await toggle.click();
		await expect(main(page).getByText('Saved.', { exact: true })).toBeVisible();
		await expect(toggle).toBeChecked({ checked: on });
	};
	await switchPage(false);
	await page.goto('/');
	await expect(main(page).getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
	await expect(row(page)).toHaveCount(0);
	await page.goto('/more');
	await expect(heading(page, 'More')).toBeVisible();
	await expect(page.getByRole('link', { name: /^Fuel prices nearby/ })).toHaveCount(0);
	await page.goto('/prices');
	await expect(heading(page, 'More')).toBeVisible();
	await expect(page).toHaveURL(/\/more$/);
	await switchPage(true);
	await page.goto('/more');
	await expect(page.getByRole('link', { name: /^Fuel prices nearby/ })).toBeVisible();

	// Nothing but the stubbed provider was asked for, and no referrer went along.
	expect(seen.urls).toEqual(['https://benzin.tcs.ch/']);
});
