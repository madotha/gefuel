import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import {
	acceptElsewhere,
	expectHome,
	expectVehicle,
	firstRunToTotpStep,
	moreList,
	newPassword,
	newUsername,
	openMore,
	signIn,
	skipVehicle,
	useVehicle
} from './totp-flow.ts';

/**
 * The desktop layout, from 1100 px: sidebar and rail, "More" with its sections, sheets at the right edge and beside the page,
 * the administration. What the pages do is tested in their own files; 1099 px has tests/shell.spec.ts. The tests run in this
 * order on one fresh database (./dev e2e recreates it before this file runs): the first one signs up.
 */

const WIDE = { width: 1440, height: 900 };
const NARROW = { width: 1100, height: 860 };
test.use({ viewport: WIDE });

const navigation = (page: Page) =>
	page.getByRole('navigation', { name: 'Hauptnavigation', exact: true });
const place = (page: Page, name: string) =>
	navigation(page).getByRole('link', { name, exact: true });
const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const sheet = (page: Page) => page.getByRole('dialog');
const person = (page: Page, name: string) =>
	page.getByRole('row').getByRole('button', { name: new RegExp(`^${name}`) });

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

/** Someone with an account, made through the API: the page goes on as the admin. */
async function addUser(page: Page, username: string, name: string): Promise<void> {
	const invited = await call(page, 'POST', '/invitations', { note: null });
	expect(invited.status).toBe(201);
	await acceptElsewhere(page, invited.json.link, {
		username,
		display_name: name,
		password: `a long sentence for ${username}`
	});
}

const box = async (page: Page, selector: string) => {
	const found = await page.locator(selector).boundingBox();
	if (!found) throw new Error(`${selector} is not on the page`);
	return found;
};

test('the sidebar: places, vehicles as the switcher, the button for a stop; the dashboard beside it', async ({
	page
}) => {
	await firstRunToTotpStep(page);
	await expect(navigation(page)).toHaveCount(0);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	const add = place(page, 'Tankstopp erfassen');
	await expect(add).toHaveAttribute('aria-disabled', 'true');

	const made: string[] = [];
	for (const [name, kind, fuel] of [
		['Familienkombi', 'estate', 'diesel'],
		['Roadster', 'convertible', 'petrol']
	]) {
		const answer = await call(page, 'POST', '/vehicles', {
			name,
			vehicle_kind: kind,
			fuel_type: fuel,
			currency: 'CHF'
		});
		expect(answer.status).toBe(201);
		made.push(answer.json.id);
	}
	for (const plate of ['ZH 123 456', 'ZH 7'])
		await call(page, 'POST', `/vehicles/${made[0]}/plates`, { plate });
	for (const [day, km, paid] of [
		['01', '10000', '70.00'],
		['08', '10600', '72.50'],
		['15', '11200', '69.90'],
		['20', '11800', '74.00']
	]) {
		const answer = await call(page, 'POST', `/vehicles/${made[0]}/fuel-stops`, {
			occurred_at: `2026-03-${day}T08:00:00+01:00`,
			odometer_km: km,
			volume_l: '40',
			price_entry: 'total',
			pump_total: paid,
			station_name: 'Tankhof Lindenau'
		});
		expect(answer.status).toBe(201);
	}
	await page.reload();

	// The vehicles are there with fuel and role, the chosen one with its plate; the switcher at the top is gone.
	await expectVehicle(page, 'Familienkombi');
	await expect(
		navigation(page).getByRole('button', { name: /^Familienkombi/ })
	).toHaveAccessibleName('Familienkombi Diesel · Standard Kennzeichen ZH 123 456, 1 weiteres');
	await expect(navigation(page).getByRole('button', { name: /^Roadster/ })).toHaveAccessibleName(
		'Roadster Benzin · dein Fahrzeug'
	);
	await expect(page.getByRole('button', { name: /Fahrzeug wechseln$/ })).toBeHidden();

	// The dashboard has room for the last three stops and for what belongs to the vehicle.
	const main = page.getByRole('main');
	await expect(main.getByRole('heading', { name: 'Zuletzt getankt' })).toBeVisible();
	await expect(main.locator('li a[href^="/history/"]')).toHaveCount(3);
	await expect(main.getByRole('link', { name: /^Mit niemandem geteilt/ })).toHaveAttribute(
		'href',
		`/vehicles/${made[0]}`
	);
	await expect(main.getByRole('img', { name: /^Preis pro Liter an der Säule/ })).toBeVisible();
	await checkPage(page);

	for (const [name, path] of [
		['Verlauf', '/history'],
		['Kosten', '/costs'],
		['Mehr', '/more'],
		['Übersicht', '/']
	]) {
		await place(page, name).click();
		await expect(page).toHaveURL((url) => url.pathname === path);
		await expect(place(page, name)).toHaveAttribute('aria-current', 'page');
		await expect(navigation(page).locator('[aria-current]')).toHaveCount(1);
		await checkPage(page);
	}

	// One click shows the other vehicle, without a sheet; it stays after a reload.
	await useVehicle(page, 'Roadster');
	await expect(sheet(page)).toHaveCount(0);
	await expect(main.getByText('Erfasse den ersten Tankstopp für Roadster.')).toBeVisible();
	await checkPage(page);
	await page.reload();
	await expectVehicle(page, 'Roadster');
	// A vehicle's page changes with it.
	await page.goto(`/vehicles/${made[1]}`);
	await expect(pageTitle(page, 'Roadster')).toBeVisible();
	await useVehicle(page, 'Familienkombi');
	await expect(pageTitle(page, 'Familienkombi')).toBeVisible();
	await expect(page).toHaveURL(new RegExp(`${made[0]}$`));
	await checkPage(page);

	// The form for a stop is a sheet over the page, beside the sidebar.
	await add.click();
	await expect(page.getByRole('dialog', { name: 'Neuer Tankstopp', exact: true })).toBeVisible();
	await expect(navigation(page)).toBeVisible();
	await expect(page.getByLabel('Liter', { exact: true })).toBeInViewport();
	await checkPage(page);

	// From 1100 to 1279 px a rail: the names are tooltips and stay for screen readers.
	await page.setViewportSize(NARROW);
	await page.goto('/');
	expect((await box(page, 'nav.glass')).width).toBeLessThan(90);
	const other = navigation(page).getByRole('button', { name: /^Roadster/ });
	await expect(other).toHaveAccessibleName('Roadster Benzin · dein Fahrzeug');
	const tip = navigation(page).locator('.tip');
	await other.hover();
	await expect(tip).toHaveText('Roadster · Benzin · dein Fahrzeug');
	await expect(tip).toBeInViewport({ ratio: 1 });
	await page.mouse.move(700, 400);
	await expect(tip).toHaveCount(0);
	await place(page, 'Übersicht').focus();
	await page.keyboard.press('Tab');
	await expect(place(page, 'Verlauf')).toBeFocused();
	await expect(tip).toHaveText('Verlauf');
	for (const path of ['/', '/history', '/costs', '/add', '/vehicles/new', `/vehicles/${made[0]}`]) {
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		await expectNoOverflow(page, `${path} at 1100`);
		await checkPage(page);
	}
});

test('"More": the sections beside the open one, their addresses, "Back", and a window that changes its width', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await openMore(page);
	const list = moreList(page);
	const current = list.locator('[aria-current="page"]');
	await expect(current).toContainText('Fahrzeuge');
	for (const [name, title, path] of [
		['Fahrzeuge', 'Fahrzeuge', '/vehicles'],
		['Spritpreise', 'Spritpreise', '/prices'],
		['Konto und Anmeldung', 'Konto und Anmeldung', '/settings'],
		['Als App installieren', 'Als App installieren', '/install'],
		['Felder beim Tankstopp', 'Felder beim Tankstopp', '/settings/fields'],
		['Übersicht anpassen', 'Übersicht anpassen', '/settings/board'],
		['Importieren', 'Importieren', '/settings/import'],
		['Exportieren', 'Exportieren', '/settings/export'],
		['Über Gefuel', 'Über Gefuel', '/about']
	]) {
		const entry = list.getByRole('link', { name: new RegExp(`^${name}`) });
		await entry.click();
		await expect(page).toHaveURL((url) => url.pathname === path);
		await expect(pageTitle(page, title)).toBeVisible();
		await expect(current).toContainText(name);
		await expect(current).toBeInViewport({ ratio: 1 });
		// The keyboard goes on from the list; "More" stays marked.
		await expect(entry).toBeFocused();
		await expect(place(page, 'Mehr')).toHaveAttribute('aria-current', 'true');
		// Appearance, language and signing out are always in view.
		const foot = page.locator('.foot');
		for (const sign of [
			foot.getByRole('radio', { name: 'Dunkel', exact: true }),
			foot.getByRole('radio', { name: 'English', exact: true }),
			foot.getByRole('button', { name: 'Abmelden', exact: true })
		])
			await expect(sign, `at ${path}`).toBeInViewport({ ratio: 1 });
		await page.reload();
		await expect(pageTitle(page, title)).toBeVisible();
		await expect(current).toContainText(name);
		await checkPage(page);
	}
	await page.goBack();
	await expect(pageTitle(page, 'Exportieren')).toBeVisible();
	await list.getByRole('link', { name: 'Exportieren', exact: true }).focus();
	for (let i = 0; i < 4; i += 1) await page.keyboard.press('ArrowUp');
	await expect(list.getByRole('link', { name: 'Konto und Anmeldung' })).toBeFocused();
	await page.keyboard.press('Enter');
	await expect(pageTitle(page, 'Konto und Anmeldung')).toBeVisible();

	// The defaults for new vehicles stand under the vehicles; the sidebar and the choice there agree.
	await list.getByRole('link', { name: 'Fahrzeuge', exact: true }).click();
	const chosen = page.getByLabel('Standardfahrzeug', { exact: true });
	await expect(chosen.locator('option:checked')).toHaveText('Familienkombi');
	await useVehicle(page, 'Roadster');
	await expect(chosen.locator('option:checked')).toHaveText('Roadster');
	await useVehicle(page, 'Familienkombi');

	// Across the line and back: the page stays, with what is typed.
	await page.goto('/settings');
	const name = page.getByLabel('Anzeigename', { exact: true });
	await expect(name).not.toHaveValue('');
	await name.fill('Noch nicht gespeichert');
	await page.setViewportSize({ width: 1099, height: 860 });
	await expect(pageTitle(page, 'Einstellungen')).toBeVisible();
	await expect(list).toHaveCount(0);
	await expect(page.getByRole('button', { name: 'Zurück', exact: true })).toBeVisible();
	await expect(name).toHaveValue('Noch nicht gespeichert');
	await page.setViewportSize(NARROW);
	await expect(pageTitle(page, 'Konto und Anmeldung')).toBeVisible();
	await expect(name).toHaveValue('Noch nicht gespeichert');
	for (const path of [
		'/more',
		'/prices',
		'/settings',
		'/settings/fields',
		'/settings/board',
		'/settings/import',
		'/settings/export',
		'/install',
		'/about'
	]) {
		await page.goto(path);
		await expect(list).toBeVisible();
		await expectNoOverflow(page, `${path} at 1100`);
		await checkPage(page);
	}

	// A modal sheet: at the right edge over the whole height, with the focus inside.
	await page.setViewportSize(WIDE);
	await page.goto('/vehicles');
	await page
		.getByRole('main')
		.getByRole('link', { name: /^Familienkombi/ })
		.click();
	await button(page, 'Fahrzeug löschen').click();
	await expect(sheet(page)).toBeVisible();
	await expect(sheet(page).getByRole('heading', { level: 2 })).toBeFocused();
	await expect
		.poll(async () => box(page, 'dialog[open]'))
		.toEqual({ x: 1440 - 420, y: 0, width: 420, height: 900 });
	await checkPage(page);
	// The empty part of the sheet is not the scrim, the page beside it is.
	await page.mouse.click(1300, 850);
	await expect(sheet(page)).toBeVisible();
	await page.mouse.click(700, 850);
	await expect(sheet(page)).toHaveCount(0);
	await expect(button(page, 'Fahrzeug löschen')).toBeFocused();
});

test('the administration: a user in the sheet beside the table, which stays usable', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await addUser(page, 'jonas', 'Jonas Keller');
	await addUser(page, 'lea', 'Lea Muster');
	await openMore(page);
	await moreList(page).getByRole('link', { name: 'Benutzer', exact: true }).click();
	await expect(pageTitle(page, 'Benutzer')).toBeVisible();
	await expect(page.getByText('3 geladen', { exact: true })).toBeVisible();
	await expect(person(page, 'Admin')).toHaveAccessibleName(`Admin (du) @${newUsername}`);
	// The list of the sections stands beside the table.
	const list = (await moreList(page).boundingBox())!;
	expect((await box(page, 'table')).x).toBeGreaterThan(list.x + list.width - 16);
	expect((await box(page, 'tbody tr:first-child')).height).toBeLessThan(80);
	await checkPage(page);

	// With the keyboard: the focus goes into the sheet and back to the row.
	await person(page, 'Jonas').focus();
	await page.keyboard.press('Enter');
	const title = (name: string) => sheet(page).getByRole('heading', { level: 2, name, exact: true });
	await expect(title('Jonas Keller')).toBeFocused();
	await expect(sheet(page)).toContainText('@jonas');
	await expect(person(page, 'Jonas')).toHaveAttribute('aria-current', 'true');
	await expect
		.poll(async () => (await box(page, 'dialog[open]')).x + (await box(page, 'dialog[open]')).width)
		.toBe(1440);
	// Nothing lies under it: the list makes room for the table.
	await expect(moreList(page)).toBeHidden();
	expect((await box(page, 'table')).x + (await box(page, 'table')).width).toBeLessThan(1440 - 420);
	await checkPage(page);

	// The page beside it stays usable: another row, the arrows.
	await person(page, 'Lea').click();
	await expect(title('Lea Muster')).toBeFocused();
	await button(page, 'Vorheriger Benutzer').click();
	await expect(title('Jonas Keller')).toBeVisible();
	// The first one: the arrow is dimmed and keeps the focus.
	await expect(button(page, 'Vorheriger Benutzer')).toHaveAttribute('aria-disabled', 'true');
	await expect(button(page, 'Vorheriger Benutzer')).toBeFocused();
	// Closed, the list is there again.
	await page.keyboard.press('Escape');
	await expect(sheet(page)).toHaveCount(0);
	await expect(moreList(page)).toBeVisible();
	await expect(page).toHaveURL(/\/admin\/users$/);

	// However many users it showed, it was one step in the history.
	await person(page, 'Lea').click();
	await person(page, 'Jonas').click();
	await page.goBack();
	await expect(sheet(page)).toHaveCount(0);
	await expect(pageTitle(page, 'Benutzer')).toBeVisible();

	// What ends something is asked in the sheet; Escape gives the focus back to the row.
	await person(page, 'Lea').click();
	await button(page, 'Deaktivieren').click();
	await expect(sheet(page).getByText('Das Konto deaktivieren?', { exact: false })).toBeVisible();
	await button(page, 'Bestätigen').click();
	await expect(sheet(page).getByText(/^Konto deaktiviert/)).toBeVisible();
	await expect(page.getByRole('row').filter({ hasText: 'Lea Muster' })).toContainText(
		'deaktiviert'
	);
	await title('Lea Muster').focus();
	await page.keyboard.press('Escape');
	await expect(sheet(page)).toHaveCount(0);
	await expect(person(page, 'Lea')).toBeFocused();

	// A narrower window: a smaller sheet; below the line it is the phone's page, and the other way round.
	await page.setViewportSize(NARROW);
	await person(page, 'Lea').click();
	// At its place, not on the way there.
	await expect
		.poll(async () => {
			const { x, width } = await box(page, 'dialog[open]');
			return { x, width };
		})
		.toEqual({ x: 1100 - 380, width: 380 });
	await expectNoOverflow(page, 'a user beside the table at 1100');
	await checkPage(page);
	await page.setViewportSize({ width: 1099, height: 860 });
	await expect(sheet(page)).toHaveCount(0);
	await expect(button(page, 'Aktivieren')).toBeVisible();
	await expect(page.getByRole('table')).toHaveCount(0);
	await page.setViewportSize(WIDE);
	await expect(title('Lea Muster')).toBeVisible();

	// The address of the administration shows its first part here.
	await page.goto('/admin');
	await expect(pageTitle(page, 'Benutzer')).toBeVisible();
	await expect(moreList(page).getByRole('link', { name: 'Benutzer' })).toHaveAttribute(
		'aria-current',
		'page'
	);
	await page.setViewportSize(NARROW);
	for (const part of ['users', 'access', 'features', 'map', 'instance']) {
		await page.goto(`/admin/${part}`);
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		await expectNoOverflow(page, `administration, ${part}, at 1100`);
	}
});

test('the sidebar: its width, folding, what stays on this device, and the page keeps its room', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await expectHome(page);
	const edge = page.getByRole('separator', { name: 'Breite der Seitenleiste', exact: true });
	const width = async () => Math.round((await box(page, 'nav.glass')).width);
	expect(await width()).toBe(272);

	const drag = async (to: number) => {
		const line = await edge.boundingBox();
		if (!line) throw new Error('the sidebar has no edge');
		await page.mouse.move(line.x + 6, 400);
		await page.mouse.down();
		await page.mouse.move(to, 400, { steps: 5 });
		await page.mouse.up();
	};
	await drag(340);
	expect(Math.abs((await width()) - 340)).toBeLessThanOrEqual(2);
	await checkPage(page);
	await page.reload();
	await expect.poll(width).toBeGreaterThan(330);
	// With the keys: up to 480 px, Home for the standard, Enter folds and unfolds.
	await edge.focus();
	for (let i = 0; i < 4; i += 1) await page.keyboard.press('Shift+ArrowRight');
	expect(await width()).toBe(480);
	await page.keyboard.press('Home');
	expect(await width()).toBe(272);
	await page.keyboard.press('Enter');
	expect(await width()).toBeLessThan(90);
	await expect(edge).toBeFocused();
	await checkPage(page);
	await page.reload();
	await expect(button(page, 'Leiste ausklappen')).toBeVisible();
	expect(await width()).toBeLessThan(90);
	await button(page, 'Leiste ausklappen').click();
	expect(await width()).toBe(272);
	await expect(button(page, 'Leiste einklappen')).toBeFocused();
	// Far to the left it folds, and from there it opens again.
	await drag(300);
	await drag(90);
	expect(await width()).toBeLessThan(90);
	await button(page, 'Leiste ausklappen').click();
	expect(Math.abs((await width()) - 300)).toBeLessThanOrEqual(2);
	// Again right after it: Safari would drag selected text.
	await drag(90);
	await drag(320);
	expect(Math.abs((await width()) - 320)).toBeLessThanOrEqual(2);

	// In a narrow window it opens too; as wide as it gets, every page still fits beside it.
	await page.setViewportSize(NARROW);
	await expect.poll(width).toBeLessThan(90);
	await button(page, 'Leiste ausklappen').click();
	await edge.focus();
	for (let i = 0; i < 4; i += 1) await page.keyboard.press('Shift+ArrowRight');
	expect(await width()).toBe(450);
	const vehicles = await call(page, 'GET', '/vehicles');
	const first = vehicles.json[0].id;
	for (const path of ['/', '/history', '/costs', '/more', '/settings', `/vehicles/${first}`]) {
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		await expectNoOverflow(page, `${path} beside the widest sidebar`);
		await checkPage(page);
	}
	await edge.dblclick();
	await expect.poll(width).toBe(272);
});
