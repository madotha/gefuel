import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, newDevice, test } from './fixtures.ts';
import {
	acceptElsewhere,
	ask,
	expectHome,
	expectVehicle,
	freshInstance,
	newPassword,
	newUsername,
	signedIn,
	useVehicle
} from './totp-flow.ts';
import { button, field, openVehicle, openVehicles, pageTitle, row } from './vehicle-pages.ts';

/**
 * Archiving a vehicle that was sold: the sheet, what is left to look at, and the way back. What the server refuses in the archive, and to
 * whom, is tested in the backend; the rules and the words in src/lib/vehicles. The tests run in this order on one fresh database.
 */

const mia = { username: 'mia', display_name: 'Mia', password: 'ein langes Passwort 1' };

const nav = (page: Page) => page.getByRole('navigation', { name: 'Hauptnavigation', exact: true });
const go = (page: Page, name: string) => nav(page).getByRole('link', { name, exact: true }).click();
const strip = (page: Page) => page.getByText('Archiv: Polo, nur ansehen', { exact: true });
const sheet = (page: Page) => page.getByRole('dialog', { name: '„Polo“ archivieren?' });
const folded = (page: Page) => page.getByRole('main').getByText('Archiv (1)', { exact: true });
const read = (page: Page, path: string) => ask(page.context(), path, undefined, 'GET');

async function vehicleNamed(page: Page, name: string) {
	const all: { id: string; name: string; version: number }[] = await read(page, '/vehicles');
	const found = all.find((vehicle) => vehicle.name === name);
	if (!found) throw new Error(`no vehicle ${name}`);
	return found;
}
/** As another device of the owner does it. */
async function archive(page: Page, name: string, date: string): Promise<void> {
	const { id, version } = await vehicleNamed(page, name);
	await ask(page.context(), `/vehicles/${id}/archive`, { version, reason: 'sold', date });
}
/** What the app does when it comes back to the foreground. */
const again = async (page: Page) => {
	await page.reload();
	await expectHome(page);
};

test('sold: archived, looked at without a way to change anything, and back in use', async ({
	page,
	guard
}) => {
	// A date and an odometer that the server refuses.
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/archive$/);
	await freshInstance(page);
	const make = (name: string) =>
		ask(page.context(), '/vehicles', { name, fuel_type: 'petrol', currency: 'CHF' });
	const polo = await make('Polo');
	await make('Kombi');
	const path = `/vehicles/${polo.id}`;
	await ask(page.context(), '/me', { default_vehicle_id: polo.id }, 'PATCH');
	for (const [day, km] of [
		['2026-01-05', '98000'],
		['2026-02-05', '98500']
	])
		await ask(page.context(), `${path}/fuel-stops`, {
			occurred_at: `${day}T12:00:00+01:00`,
			odometer_km: km,
			volume_l: '35',
			price_entry: 'total',
			pump_total: '63.00'
		});
	await ask(page.context(), `${path}/plans`, {
		kind: 'contract',
		category: 'insurance',
		title: 'Haftpflicht',
		due_date: '2027-06-01'
	});

	await page.goto('/');
	await openVehicle(page, 'Polo');
	await button(page, 'Fahrzeug archivieren').click();
	await expect(sheet(page).getByRole('alert')).toContainText('Noch offen: Haftpflicht.');
	await checkPage(page);
	await expectNoOverflow(page, 'the sheet');
	// What the server says stands at the fields.
	await field(page, 'Datum').fill('2026-02-01');
	await field(page, 'Letzter Kilometerstand (optional)').fill('98400');
	await field(page, 'Verkaufspreis (optional)').fill('4200');
	await button(page, 'Archivieren').click();
	await expect(sheet(page).getByText(/^Es gibt einen Tankstopp von einem späteren/)).toBeVisible();
	await field(page, 'Datum').fill('2026-03-01');
	await button(page, 'Archivieren').click();
	await expect(sheet(page).getByText(/^Ein Tankstopp hat einen höheren/)).toBeVisible();
	await field(page, 'Letzter Kilometerstand (optional)').fill('98600');
	await button(page, 'Archivieren').click();

	const main = page.getByRole('main');
	await expect(sheet(page)).toHaveCount(0);
	await expect(main.getByText(/^Archiviert: verkauft am 0?1\.0?3\.2026$/)).toBeVisible();
	await expect(main.getByText(/^4\D?200[.,]00 CHF$/)).toBeVisible();
	await expect(main.getByRole('button')).toHaveText([
		'Zurück',
		'Verlauf und Kosten ansehen',
		/^\s*Tankstopps als CSV exportieren/,
		'Wieder aktivieren',
		'Fahrzeug löschen'
	]);
	await checkPage(page);
	await expectNoOverflow(page, 'the archived vehicle');

	// Out of the way: the app shows the other one, and the archive is folded away.
	await go(page, 'Übersicht');
	await expectVehicle(page, 'Kombi');
	await openVehicles(page);
	await expect(row(page, 'Polo')).toBeHidden();
	await folded(page).click();
	await expect(row(page, 'Polo')).toHaveAccessibleName('Polo Verkauft 2026');
	await checkPage(page);
	await expectNoOverflow(page, 'the list');

	// Everything of it, only to look at.
	await row(page, 'Polo').click();
	await button(page, 'Verlauf und Kosten ansehen').click();
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await expect(strip(page)).toBeVisible();
	const add = nav(page).getByRole('link', { name: 'Tankstopp erfassen', exact: true });
	await expect(add).toHaveAttribute('aria-disabled', 'true');
	await expect(main.getByText('Nur lesen', { exact: true })).toHaveCount(0);
	await checkPage(page);
	await expectNoOverflow(page, 'the history');
	const stop = isDesktop(page) ? page.locator('tr.stop') : main.locator('ul.card a');
	await stop.first().click();
	await expect(
		page.getByText('Dieses Fahrzeug ist im Archiv. Du kannst es nur ansehen.')
	).toBeVisible();
	await expect(button(page, 'Bearbeiten')).toHaveCount(0);
	await page.goBack();
	await go(page, 'Kosten');
	await expect(strip(page)).toBeVisible();
	await expect(main.getByText('Haftpflicht')).toHaveCount(isDesktop(page) ? 1 : 0);
	await expectNoOverflow(page, 'the costs');
	// It lasts over a reload, and the server knows nothing of it.
	await page.reload();
	await expect(strip(page)).toBeVisible();
	expect((await read(page, '/me')).default_vehicle_id).not.toBe(polo.id);
	await go(page, 'Übersicht');
	await expect(strip(page)).toBeVisible();
	await checkPage(page);
	await button(page, 'Beenden').click();
	await expect(strip(page)).toHaveCount(0);
	await expectVehicle(page, 'Kombi');

	// Another vehicle ends it, too.
	await openVehicles(page);
	await folded(page).click();
	await row(page, 'Polo').click();
	await button(page, 'Verlauf und Kosten ansehen').click();
	await expect(strip(page)).toBeVisible();
	await useVehicle(page, 'Kombi');
	await expect(strip(page)).toHaveCount(0);

	await openVehicles(page);
	// Opened once, the archive stays open.
	await row(page, 'Polo').click();
	await button(page, 'Wieder aktivieren').click();
	const question = page.getByRole('dialog', { name: '„Polo“ wieder aktivieren?' });
	await expect(question).toContainText('trägt Gefuel nicht nachträglich ein');
	await checkPage(page);
	await question.getByRole('button', { name: 'Wieder aktivieren', exact: true }).click();
	await expect(main.getByText('„Polo“ ist wieder in Gebrauch.')).toBeVisible();
	await expect(button(page, 'Fahrzeug archivieren')).toBeVisible();
	await openVehicles(page);
	await expect(row(page, 'Polo')).toBeVisible();
	await expect(folded(page)).toHaveCount(0);
});

test('a member is told, and a stop that comes too late goes to another vehicle', async ({
	page,
	browser,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops$/);
	await signedIn(page, newUsername, newPassword);
	const polo = await vehicleNamed(page, 'Polo');
	const { link } = await ask(page.context(), '/invitations', { note: null });
	await acceptElsewhere(page, link, mia);
	const shared = await ask(page.context(), `/vehicles/${polo.id}/invitations`, { role: 'member' });

	const device = await newDevice(browser);
	const member = await device.newPage();
	await signedIn(member, mia.username, mia.password);
	await ask(device, '/invitations/join', { token: new URL(shared.link).hash.slice(1) });
	await ask(device, '/vehicles', { name: 'Roller', fuel_type: 'petrol', currency: 'CHF' });
	await again(member);
	await expectVehicle(member, 'Polo');

	// Logged without reception, today; meanwhile the owner sells the vehicle.
	await member.route('**/fuel-stops', (route) => route.abort());
	await go(member, 'Tankstopp erfassen');
	await field(member, 'Liter').fill('30');
	// The switch above the field has an option of the same name.
	await member.getByRole('textbox', { name: 'Bezahlter Preis', exact: true }).fill('54');
	await field(member, 'Kilometerstand').fill('99000');
	await member.locator('.footer button[type=submit]').click();
	await expect(member.getByText('1 Tankstopp noch nicht synchronisiert')).toBeVisible();
	// The form has given the stop away: while it is open it would say itself that the vehicle is archived.
	await expect(member.locator('dialog[open]')).toHaveCount(0);
	await archive(page, 'Polo', '2026-03-01');
	await member.unroute('**/fuel-stops');
	// The app may have tried again by itself already: then its button is gone. Being online again does the same as the button.
	await member.evaluate(() => dispatchEvent(new Event('online')));
	const refused = member
		.getByRole('link')
		.filter({ hasText: 'nimmt diesen Tankstopp nicht mehr an' });
	await expect(refused).toBeVisible();
	await again(member);
	await expectVehicle(member, 'Roller');

	await refused.click();
	await button(member, 'Korrigieren').click();
	// Its own vehicle is no choice any more: nothing typed would help.
	const target = member.getByRole('combobox', { name: 'Fahrzeug', exact: true });
	await expect(target.getByRole('option', { name: /Polo/ })).toHaveCount(0);
	await target.selectOption({ label: 'Roller' });
	await member.locator('.footer button[type=submit]').click();
	await expect(member.getByText('Bitte prüfen', { exact: true })).toHaveCount(0);
	const { id: roller } = await vehicleNamed(member, 'Roller');
	await expect
		.poll(async () => (await read(member, `/vehicles/${roller}/fuel-stops`)).stops.length)
		.toBe(1);

	await member.goto('/inbox');
	await expect(member.getByRole('main').getByText('„Polo“ ist jetzt im Archiv')).toBeVisible();
	// A member can look and leave.
	await openVehicles(member);
	await folded(member).click();
	await row(member, 'Polo').click();
	await expect(button(member, 'Verlauf und Kosten ansehen')).toBeVisible();
	await expect(button(member, 'Fahrzeug verlassen')).toBeVisible();
	await expect(button(member, 'Wieder aktivieren')).toHaveCount(0);
	await expect(button(member, 'Als Standardfahrzeug verwenden')).toHaveCount(0);
	await checkPage(member);
	await device.close();
});

test('with everything in the archive the app offers a new vehicle and the archive', async ({
	page
}) => {
	await signedIn(page, newUsername, newPassword);
	const all: { name: string; archived: object | null }[] = await read(page, '/vehicles');
	for (const { name } of all.filter(({ archived }) => !archived))
		await archive(page, name, '2026-03-01');
	await again(page);
	await expect(page.getByText('Kein Fahrzeug in Gebrauch', { exact: true })).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'no vehicle in use');
	await page.getByRole('link', { name: 'Archiv ansehen', exact: true }).click();
	// There is nothing to fold it away for.
	await expect(row(page, 'Kombi')).toBeVisible();
	await expect(row(page, 'Polo')).toBeVisible();
	await checkPage(page);
});
