import type { Locator } from '@playwright/test';
import { checkPage, expect, phoneLayout, test } from './fixtures.ts';
import {
	acceptElsewhere,
	ask,
	backToMore,
	dropSession,
	expectHome,
	freshInstance,
	leaveApp,
	newPassword,
	newUsername,
	signedIn,
	useSession
} from './totp-flow.ts';
import {
	asDriver,
	call,
	driver,
	driverPassword,
	iconOf,
	openVehicle,
	openVehicles,
	pageTitle,
	pill,
	row
} from './vehicle-pages.ts';

/**
 * More of the vehicle pages: the plates in every place, and a shared vehicle as a member sees it. The tests run in this order on one fresh
 * database. Sharing itself has its own file (sharing.spec.ts); that the server allows each role only what it may is tested in
 * backend/crates/gefuel/tests/server/vehicles.rs.
 */

test('the plate badge: one, several, none and a long one, in the list, the sheet and on the page', async ({
	page
}) => {
	await phoneLayout(page);
	// Two accounts, through the API: the admin and the driver, whose vehicles these are.
	await freshInstance(page);
	// The admin has a vehicle of their own, beside the one that is shared with them later.
	expect(
		(await call(page, 'POST', '/vehicles', { name: 'Kombi', fuel_type: 'diesel' })).status
	).toBe(201);
	const created = await call(page, 'POST', '/invitations', { note: null });
	expect(created.status).toBe(201);
	await acceptElsewhere(page, created.json.link, {
		username: driver,
		display_name: 'Mia',
		password: driverPassword // repo-check: allow (made up)
	});
	await dropSession(page);

	await asDriver(page);
	const long = 'WOB-LT 1234 H 04-10X';
	for (const [name, type, plates] of [
		['Familienkombi', 'estate', ['ZH 123 456', 'ZH 7', 'ZH 8']],
		['Roadster', 'convertible', ['ZH 4711', 'ZH 4712']],
		['Stadtroller', 'moped', []],
		['Oldtimer', 'tractor', [long]]
	] as const) {
		const made = await call(page, 'POST', '/vehicles', {
			name,
			vehicle_kind: type,
			fuel_type: 'petrol'
		});
		expect(made.status).toBe(201);
		for (const plate of plates) {
			const added = await call(page, 'POST', `/vehicles/${made.json.id}/plates`, { plate });
			expect(added.status).toBe(201);
		}
	}
	const spoken: [string, string][] = [
		['Familienkombi', ' Kennzeichen ZH 123 456, 2 weitere'],
		['Roadster', ' Kennzeichen ZH 4711, 1 weiteres'],
		['Stadtroller', ''],
		['Oldtimer', ` Kennzeichen ${long}`]
	];

	const badge = (place: Locator, plate: string) => place.getByText(plate, { exact: true });
	const cut = (place: Locator, plate: string) =>
		badge(place, plate).evaluate((element) => element.scrollWidth > element.clientWidth);

	await openVehicles(page);
	for (const [name, plate] of spoken) {
		await expect(row(page, name)).toHaveAccessibleName(
			new RegExp(`^${name} Benzin · dein Fahrzeug( · Standard)?${plate}$`)
		);
	}
	await expect(row(page, 'Familienkombi').getByText('+2', { exact: true })).toBeVisible();
	expect(new Set(await Promise.all(spoken.map(([name]) => iconOf(row(page, name))))).size).toBe(4);
	// No plate, no empty line for it.
	const heightOf = async (name: string) => (await row(page, name).boundingBox())?.height ?? 0;
	expect(await heightOf('Stadtroller')).toBeLessThan(await heightOf('Roadster'));
	expect(await cut(row(page, 'Oldtimer'), long)).toBe(false);
	await checkPage(page);

	// The sheet of the vehicle switcher.
	await backToMore(page);
	await pill(page).click();
	const sheet = page.getByRole('dialog', { name: 'Fahrzeug wählen', exact: true });
	for (const [name, plate] of spoken) {
		await expect(sheet.getByRole('button', { name: new RegExp(`^${name}`) })).toHaveAccessibleName(
			new RegExp(`^${name} Benzin · dein Fahrzeug( · Standard)?${plate}$`)
		);
	}
	await checkPage(page);
	await sheet.getByRole('button', { name: /^Familienkombi/ }).click();
	await expect(sheet).toHaveCount(0);

	// On the page: the first plate on the teal card, every plate whole in its own section.
	await openVehicle(page, 'Familienkombi');
	await expect(page.getByText('Kennzeichen ZH 123 456, 2 weitere', { exact: true })).toHaveCount(1);
	await expect(page.getByText('ZH 123 456', { exact: true })).toHaveCount(2);
	await expect(page.getByText('Kombi', { exact: true })).toBeVisible();
	await checkPage(page);
	await openVehicle(page, 'Stadtroller');
	await expect(page.locator('.hero')).toHaveText('Benzin · dein Fahrzeug');
});

test('members and read-only members see a shared vehicle without the owner’s controls', async ({
	page
}) => {
	// The driver shares a vehicle with the admin, who has none of the rights that come with it by being an admin.
	await asDriver(page);
	const { json: earlier } = await call(page, 'GET', '/vehicles');
	await leaveApp(page);
	for (const { id } of earlier) await ask(page.context(), `/vehicles/${id}`, undefined, 'DELETE');
	await page.goto('/');
	await expectHome(page);
	const { json: owner } = await call(page, 'GET', '/me');
	const made = await call(page, 'POST', '/vehicles', { name: 'Leihwagen', fuel_type: 'cng' });
	expect(made.status).toBe(201);
	const path = `/vehicles/${made.json.id}`;
	expect(
		(await call(page, 'POST', `${path}/plates`, { plate: 'BE 1', note: 'Winter' })).status
	).toBe(201);
	const shared = await call(page, 'POST', `${path}/invitations`, { role: 'member' });
	expect(shared.status).toBe(201);
	const sessions = { driver: await page.context().cookies() };
	await dropSession(page);
	await signedIn(page, newUsername, newPassword);
	const token = new URL(shared.json.link).hash.slice(1);
	expect((await call(page, 'POST', '/invitations/join', { token })).status).toBe(200);
	const { json: reader } = await call(page, 'GET', '/me');
	const session = await page.context().cookies();

	for (const [role, label] of [
		['member', 'Mitglied'],
		['read_only', 'Nur lesen']
	]) {
		await useSession(page, sessions.driver);
		await page.goto('/login');
		const changed = await call(page, 'PUT', `${path}/members/${reader.id}`, { role });
		expect(changed.status).toBe(200);
		await useSession(page, session);
		await page.goto('/');
		await openVehicles(page);
		await expect(row(page, 'Leihwagen')).toContainText(
			`Erdgas (CNG) · geteilt von ${owner.display_name}`
		);
		await expect(row(page, 'Leihwagen').getByText(label, { exact: true })).toBeVisible();
		await checkPage(page);
		await row(page, 'Leihwagen').click();
		await expect(pageTitle(page, 'Leihwagen')).toBeVisible();
		await expect(page.getByText(label, { exact: true }).first()).toBeVisible();
		await expect(
			page.getByText(`Nur ${owner.display_name} kann diese Angaben ändern.`)
		).toBeVisible();
		// On the teal card and in the section with the notes.
		await expect(page.getByText('BE 1', { exact: true })).toHaveCount(2);
		await expect(page.getByRole('listitem').filter({ hasText: 'BE 1' })).toBeVisible();
		await expect(page.getByText('Winter', { exact: true })).toBeVisible();
		// Nothing to edit, order, add or delete: only what concerns the reader.
		await expect(page.getByRole('main').getByRole('button')).toHaveText([
			'Zurück',
			'Fahrzeug verlassen',
			/^\s*Tankstopps als CSV exportieren/,
			'Als Standardfahrzeug verwenden'
		]);
		await checkPage(page);
	}
});
