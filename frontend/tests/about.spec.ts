import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep, openMore, skipVehicle } from './totp-flow.ts';

/**
 * "Help" and "About Gefuel": where the links lead and that they leave the app in a new tab. GitHub is never loaded: the
 * one address that is opened is answered by a stub, and the guard fails the test if the app itself asks another host.
 */

const project = 'https://github.com/madotha/gefuel';
const main = (page: Page) => page.getByRole('main');

async function leavesTheApp(link: Locator, address: string): Promise<void> {
	await expect(link).toHaveAttribute('href', address);
	await expect(link).toHaveAttribute('target', '_blank');
	await expect(link).toHaveAttribute('rel', 'noopener noreferrer');
	await expect(link).toHaveAccessibleName(/Öffnet eine Website im Browser\.$/);
}

test('help and about: addresses, a new tab without a referrer, the version @one-size', async ({
	page,
	context
}) => {
	const referrers: (string | undefined)[] = [];
	await context.route('https://*/**', (route) => {
		referrers.push(route.request().headers()['referer']);
		return route.fulfill({ status: 200, contentType: 'text/html', body: '<title>stub</title>' });
	});
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);

	await openMore(page);
	const help = main(page).getByRole('link', { name: /^Anleitung/ });
	await leavesTheApp(help, `${project}/wiki/User-Guide`);
	await expect(main(page)).toContainText('braucht eine Verbindung');
	await checkPage(page);
	const [tab] = await Promise.all([context.waitForEvent('page'), help.click()]);
	await tab.waitForLoadState();
	expect(tab.url()).toBe(`${project}/wiki/User-Guide`);
	expect(referrers).toEqual([undefined]);
	await tab.close();

	await main(page).getByRole('link', { name: 'Über Gefuel', exact: true }).click();
	await expect(page).toHaveURL(/\/about$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Über Gefuel' })).toBeVisible();
	const { version } = JSON.parse(
		readFileSync(new URL('../package.json', import.meta.url), 'utf8')
	) as { version: string };
	await expect(main(page).getByText(version, { exact: true })).toBeVisible();
	const link = (name: RegExp) => main(page).getByRole('link', { name });
	// What's new: the newest list, the older ones behind a tap, and all changes on GitHub.
	const newest = main(page).getByRole('heading', { level: 2, name: /^Neu in / });
	await expect(newest).toHaveCount(1);
	const release = (await newest.innerText()).replace('Neu in ', '');
	await leavesTheApp(
		link(/^Alle Änderungen/),
		version.includes('-') ? `${project}/releases` : `${project}/releases/tag/v${release}`
	);
	const older = main(page).getByRole('heading', { level: 3, name: 'Neu in 0.4.0', exact: true });
	await expect(older).toBeHidden();
	await main(page).getByText('Frühere Versionen', { exact: true }).click();
	await expect(older).toBeVisible();
	await expect(main(page)).toContainText('Wechselkurse:');
	await leavesTheApp(link(/^Quellcode/), project);
	await leavesTheApp(link(/^Lizenz/), `${project}/blob/main/LICENSE`);
	await leavesTheApp(link(/^Problem melden/), `${project}/issues`);
	await checkPage(page);
	await page.setViewportSize({ width: 320, height: 568 });
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
	});
	await expectNoOverflow(page, 'about at 320, text 200%');

	await page.getByRole('button', { name: 'Mehr', exact: true }).click();
	await expect(page).toHaveURL(/\/more$/);
});
