import type { Page } from '@playwright/test';
import { swipe as swipeLink } from './finger.ts';
import { checkPage, expect, expectNoOverflow, newDevice, test } from './fixtures.ts';
import {
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signIn,
	skipVehicle
} from './totp-flow.ts';

/**
 * Selecting several stops on the phone: the mode and its bar in place of the tab bar. The actions, their questions and
 * reports are the desktop's and tested there (history-select). The tests run in this order on one fresh database.
 */

const COUNT = 60;
const DAY = 86_400_000;

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const entries = (page: Page) => page.locator('main ul.card > li');
const box = (page: Page, i: number) => entries(page).nth(i).getByRole('checkbox');
const bar = (page: Page) => page.locator('.bar.glass');
const actions = (page: Page) => page.getByRole('toolbar', { name: 'Auswahl' }).getByRole('button');
const tabs = (page: Page) => page.getByRole('navigation');
const message = (page: Page) => page.locator('.messages').getByRole('status').first();

async function call(page: Page, method: string, path: string, body?: unknown) {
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

async function openHistory(page: Page): Promise<void> {
	await signIn(page, newUsername, newPassword);
	await page.goto('/history');
	await expect(entries(page).first()).toBeVisible();
}

test('two stops: ticked by a tap, deleted, and brought back', async ({ page }) => {
	test.setTimeout(150_000);
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	for (let i = COUNT - 1; i >= 0; i -= 1) {
		const added = await call(page, 'POST', `/vehicles/${made.json.id}/fuel-stops`, {
			occurred_at: new Date(Date.now() - (i + 1) * DAY).toISOString(),
			odometer_km: String(90_000 - i * 500),
			volume_l: '30',
			price_entry: 'total',
			pump_total: '60.00',
			station_name: 'Tankhof Lindenau'
		});
		expect(added.status, JSON.stringify(added.json)).toBe(201);
	}
	await call(page, 'PATCH', '/me', { default_vehicle_id: made.json.id });
	await page.goto('/history');
	await expect(entries(page)).toHaveCount(50);
	await checkPage(page);

	await button(page, 'Auswählen').click();
	await expect(tabs(page)).toHaveCount(0);
	await expect(button(page, 'Alle auswählen')).toBeFocused();
	await expect(bar(page)).toHaveText('Tippe die Tankstopps an');
	await expect(actions(page)).toHaveCount(0);
	await checkPage(page);

	// Anywhere on the entry, and nothing opens.
	await entries(page).nth(0).getByText('CHF', { exact: true }).click({ force: true });
	await box(page, 1).click();
	await expect(page).toHaveURL(/\/history$/);
	await expect(bar(page)).toContainText('2 ausgewählt');
	await expect(bar(page)).toContainText('60.00 L · 120.00 CHF');
	await expect(actions(page)).toHaveText(['Tankstelle setzen', 'Exportieren', 'Löschen']);
	await expect(page.locator('main > [role=status]').last()).toHaveText('2 ausgewählt');
	await checkPage(page);

	await actions(page).nth(2).click();
	// Nothing is left selected: the mode ends, as the desktop's bar goes.
	await expect(message(page)).toContainText('2 Tankstopps gelöscht.');
	await expect(button(page, 'Auswählen')).toBeFocused();
	await expect(tabs(page)).toBeVisible();
	await expect(bar(page)).toHaveCount(0);
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('2 Tankstopps wiederhergestellt.');
	await expect(button(page, 'Auswählen')).toBeVisible();
	expect(await page.evaluate(() => JSON.stringify(history.state))).not.toContain('selecting');
});

test('the mode: all, none, and its three ends', async ({ page }) => {
	await openHistory(page);
	await button(page, 'Auswählen').click();
	await button(page, 'Alle auswählen').click();
	await expect(page.getByText('Alle 50 geladenen Tankstopps sind ausgewählt.')).toBeVisible();
	await button(page, `Alle ${COUNT} Tankstopps auswählen`).click();
	await expect(bar(page)).toContainText(`${COUNT} ausgewählt`);
	await button(page, 'Keine auswählen').click();
	await expect(bar(page)).toHaveText('Tippe die Tankstopps an');

	// The question before deleting is a step of its own: "Back" closes it, and only the next one ends the mode.
	await box(page, 3).click();
	await actions(page).nth(0).click();
	await expect(page.getByRole('dialog', { name: 'Tankstelle setzen' })).toBeVisible();
	await page.goBack();
	await expect(page.getByRole('dialog')).toHaveCount(0);
	await expect(bar(page)).toContainText('1 ausgewählt');
	await page.goBack();
	await expect(bar(page)).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
	await expect(button(page, 'Auswählen')).toBeFocused();

	// A finger that rests on an entry: the mode starts with it ticked, and letting go changes nothing.
	const point = { pointerId: 9, pointerType: 'touch', isPrimary: true, clientX: 150, clientY: 250 };
	await entries(page).nth(1).locator('a').dispatchEvent('pointerdown', point);
	// A mouse that moves meanwhile, as WebKit reports when the page changes below it, is not this finger.
	const mouse = { pointerId: 1, pointerType: 'mouse', isPrimary: true, clientX: 20, clientY: 20 };
	await page.locator('main').dispatchEvent('pointermove', mouse);
	await expect(bar(page)).toContainText('1 ausgewählt');
	await page.locator('main').dispatchEvent('pointerup', point);
	await entries(page).nth(1).getByRole('checkbox').dispatchEvent('click');
	await expect(box(page, 1)).toBeChecked();
	await button(page, 'Fertig').click();
	await expect(page).toHaveURL(/\/history$/);

	// "Done", also tapped twice, takes back one step; nothing is remembered.
	await button(page, 'Auswählen').click();
	await box(page, 0).click();
	await button(page, 'Fertig').dblclick();
	await expect(button(page, 'Auswählen')).toBeVisible();
	await expect(page).toHaveURL(/\/history$/);
	await button(page, 'Auswählen').click();
	await expect(bar(page)).toHaveText('Tippe die Tankstopps an');
	await button(page, 'Fertig').click();
	await entries(page).nth(0).getByRole('link').click();
	await expect(page).toHaveURL(/\/history\/.+/);
});

test('small windows and very large text: everything fits, and nothing lies under the bar', async ({
	page
}) => {
	await openHistory(page);
	for (const [width, height, text] of [
		[320, 568, '100%'],
		[320, 568, '200%']
	] as const) {
		const what = `at ${width}, text ${text}`;
		await page.setViewportSize({ width, height });
		await page.goto('/history');
		await expect(entries(page).first()).toBeVisible();
		await page.evaluate((value) => {
			document.documentElement.style.fontSize = value;
		}, text);
		await expectNoOverflow(page, `the button ${what}`);
		await button(page, 'Auswählen').click();
		await expectNoOverflow(page, `nothing selected ${what}`);
		await button(page, 'Alle auswählen').click();
		await button(page, `Alle ${COUNT} Tankstopps auswählen`).click();
		await expect(bar(page)).toContainText(`${COUNT} ausgewählt`);
		await expectNoOverflow(page, `all selected ${what}`);
		await checkPage(page);
		const part = await bar(page).evaluate((element) => element.clientHeight / innerHeight);
		expect(part, `the bar leaves room for the list ${what}`).toBeLessThan(0.5);
		// The last entry can be scrolled clear of the bar.
		await expect
			.poll(async () => {
				await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
				return entries(page).count();
			})
			.toBe(COUNT);
		const gap = () =>
			page.evaluate(() => {
				scrollTo(0, document.documentElement.scrollHeight);
				const last = [...document.querySelectorAll('main ul.card > li')].at(-1)!;
				return (
					document.querySelector('.bar.glass')!.getBoundingClientRect().top -
					last.getBoundingClientRect().bottom
				);
			});
		await expect.poll(gap).toBeGreaterThan(0);
		// A message stands above the bar.
		const saved = page.waitForEvent('download');
		await actions(page).nth(1).click();
		await saved;
		await expect(message(page)).toContainText('Gespeichert');
		await expect(bar(page)).toContainText(`${COUNT} ausgewählt`);
		const over = await page.evaluate(
			() =>
				document.querySelector('.messages')!.getBoundingClientRect().bottom -
				document.querySelector('.bar.glass')!.getBoundingClientRect().top
		);
		expect(over, `the message stands above the bar ${what}`).toBeLessThanOrEqual(0);
	}
});

test('read-only: only the export, and why; without a connection no selecting', async ({
	page,
	browser,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\//);
	await openHistory(page);
	const { json: vehicles } = await call(page, 'GET', '/vehicles');
	const { json } = await call(page, 'POST', '/invitations', { note: null });
	const context = await newDevice(browser);
	const reader = await context.newPage();
	await reader.goto('/login');
	const account = await call(reader, 'POST', '/invitations/accept', {
		token: new URL(json.link).hash.slice(1),
		username: 'jonas',
		display_name: 'Jonas Example',
		password: 'a long sentence for jonas'
	});
	expect(account.status).toBe(200);
	const settings = {
		instance_name: 'E2E',
		default_language: 'de',
		default_currency: 'CHF',
		share_from_list: true
	};
	expect((await call(page, 'PUT', '/admin/instance', settings)).status).toBe(200);
	const kombi = vehicles.find((vehicle: { name: string }) => vehicle.name === 'Kombi').id;
	const body = { user_id: account.json.id, role: 'read_only' };
	expect((await call(page, 'POST', `/vehicles/${kombi}/members`, body)).status).toBe(201);
	await reader.goto('/history');
	await button(reader, 'Auswählen').click();
	await expect(bar(reader)).toHaveText('Tippe die Tankstopps an');
	await box(reader, 1).click();
	await expect(bar(reader)).toContainText('Nur lesen: Du kannst exportieren, aber nichts ändern.');
	await expect(actions(reader)).toHaveText(['Exportieren']);
	await checkPage(reader);
	await context.close();

	await button(page, 'Auswählen').click();
	await box(page, 0).click();
	await page.route('**/api/v1/**', (route) => route.abort());
	await actions(page).nth(2).click();
	await expect(bar(page)).toContainText('Keine Verbindung');
	await expect(actions(page)).toHaveCount(0);
	await expect(box(page, 1)).toBeDisabled();
	await button(page, 'Fertig').click();
	const start = button(page, 'Auswählen');
	await expect(start).toHaveAttribute('aria-disabled', 'true');
	await expect(start).toHaveAccessibleDescription('Auswählen braucht eine Verbindung.');
	await start.click({ force: true });
	await expect(bar(page)).toHaveCount(0);
	await checkPage(page);
});

const swipe = (page: Page, i: number, across: number, down = 0) =>
	swipeLink(entries(page).nth(i).locator('a'), across, down);

test('swiped to the left: only the button deletes, one is open at a time, and the undo', async ({
	page,
	guard
}) => {
	// The question about the consumption is a refusal first.
	guard.allowFailedLoad(/\/fuel-stops\/[^/]+$/);
	await openHistory(page);
	const remove = button(page, 'Löschen');
	const left = (i: number) =>
		entries(page)
			.nth(i)
			.locator('a')
			.evaluate((link) => link.getBoundingClientRect().left);
	const rest = await left(0);

	// Down, at a slant and to the right: nothing is uncovered.
	for (const [across, down] of [
		[-8, 90],
		[-60, -60],
		[90, 0]
	] as const) {
		await swipe(page, 0, across, down);
		await expect(remove).toHaveCount(0);
		expect(await left(0)).toBe(rest);
	}

	// Far and fast is no more than open.
	await swipe(page, 0, -230);
	await expect(remove).toHaveCount(1);
	expect(await left(0)).toBeLessThan(rest - 80);
	await expect(page).toHaveURL(/\/history$/);
	await expect(entries(page)).toHaveCount(50);
	await checkPage(page);

	await swipe(page, 1, -120);
	await expect(remove).toHaveCount(1);
	expect(await left(0)).toBe(rest);
	// A tap elsewhere closes it, and does nothing else.
	await button(page, 'Auswählen').click();
	await expect(remove).toHaveCount(0);
	await expect(bar(page)).toHaveCount(0);

	const newest = await entries(page).first().locator('a').getAttribute('href');
	await swipe(page, 0, -120);
	await remove.click();
	await expect(message(page)).toContainText('gelöscht');
	await expect(entries(page).first().getByText('60.00', { exact: false })).toBeVisible();
	await message(page).getByRole('button', { name: 'Rückgängig' }).click();
	await expect(message(page)).toContainText('Der Tankstopp ist wieder da.');
	// The list follows the message: a row that comes in above moves the others down, and the scroll to the button closes it.
	await expect(entries(page).first().locator('a')).toHaveAttribute('href', newest ?? '');

	// Between others the question comes, over the list.
	await swipe(page, 2, -120);
	await remove.click();
	const asked = page.getByRole('dialog', { name: 'War das ein echter Tankstopp?' });
	await expect(asked).toBeVisible();
	await page.goBack();
	await expect(asked).toHaveCount(0);
	await expect(page).toHaveURL(/\/history$/);
});
