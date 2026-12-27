import type { Locator, Page } from '@playwright/test';
import { expect, isDesktop } from './fixtures.ts';
import { expectHome, moreList, openMore, openSettings, signedIn, useSession } from './totp-flow.ts';

/** What the tests of the vehicle pages share (vehicles.spec.ts, vehicles-shared.spec.ts). */

export const driver = 'mia';
export const driverPassword = 'a long sentence for the driver';

export const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
export const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
export const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
export const choice = (page: Page, name: string) =>
	page.getByRole('combobox', { name, exact: true });
export const chooseFuel = (page: Page, label: string) =>
	choice(page, 'Treibstoff').selectOption({ label });
export const otherFuel = (page: Page) =>
	page.getByRole('textbox', { name: 'Welcher Treibstoff? (optional)', exact: true });
/** The row with the vehicle type, and the sheet it opens. */
export const kindRow = (page: Page) => page.getByRole('button', { name: /^Fahrzeugart / });
export const kinds = (page: Page) => page.getByRole('dialog', { name: 'Fahrzeugart', exact: true });
export const kind = (page: Page, name: string) =>
	kinds(page).getByRole('radio', { name, exact: true });
/** One tap on the row, one on the tile. */
export async function chooseKind(page: Page, name: string): Promise<void> {
	await kindRow(page).click();
	await kind(page, name).click();
	await expect(kinds(page)).toHaveCount(0);
	await expect(kindRow(page)).toHaveAccessibleName(`Fahrzeugart ${name}`);
	await expect(kindRow(page)).toBeFocused();
}
export const iconOf = async (row: Locator) => row.locator('svg path').first().getAttribute('d');
export const pill = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ });
/** The teal card on a vehicle's page. */
export const card = (page: Page) => page.getByRole('main').locator('.hero');
/** A vehicle in the list. */
export const row = (page: Page, name: string) =>
	page.getByRole('main').getByRole('link', { name: new RegExp(`^${name} `) });

/** The driver's session goes on from test to test; after a failed one a new worker has to sign in. */
let session: Awaited<ReturnType<ReturnType<Page['context']>['cookies']>> = [];
export async function asDriver(page: Page): Promise<void> {
	if (session.length === 0) {
		await signedIn(page, driver, driverPassword);
		session = await page.context().cookies();
		return;
	}
	await useSession(page, session);
	await page.goto('/');
	await expectHome(page);
}

/** Calls the API as the signed-in user, as another device of theirs would. */
export async function call(page: Page, method: string, path: string, body?: unknown) {
	return page.evaluate(
		async ([verb, url, json]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: verb as string,
				...(json === undefined
					? {}
					: { headers: { 'content-type': 'application/json' }, body: JSON.stringify(json) })
			});
			const text = await response.text();
			return { status: response.status, json: text ? JSON.parse(text) : null };
		},
		[method, path, body] as const
	);
}

export async function openVehicles(page: Page): Promise<void> {
	await openMore(page);
	const list = isDesktop(page) ? moreList(page) : page.getByRole('main');
	await list.getByRole('link', { name: 'Fahrzeuge', exact: true }).click();
	// On the desktop "More" shows the vehicles as well: only the address tells that the page has changed.
	await expect(page).toHaveURL(/\/vehicles$/);
	await expect(pageTitle(page, 'Fahrzeuge')).toBeVisible();
}

/** The settings for new vehicles: in the settings, on the desktop below the vehicles. */
export const openDefaults = (page: Page) =>
	isDesktop(page) ? openVehicles(page) : openSettings(page);

export async function openVehicle(page: Page, name: string): Promise<void> {
	await openVehicles(page);
	await row(page, name).click();
	await expect(pageTitle(page, name)).toBeVisible();
}
