import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	dropSession,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signIn,
	skipVehicle
} from './totp-flow.ts';

/**
 * The history and the page of a fuel stop. The tests run in this order on one fresh database (./dev e2e recreates it
 * before this file runs). The stops are made through the API; the form that makes them has its own test file. On the
 * desktop the same happens in the table and the sheet beside it; what only those have is in history-table.spec.ts.
 */

const tab = (page: Page, name: string) =>
	page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name, exact: true });
/** A stop's title is the page's on the phone and the sheet's on the desktop. */
const pageTitle = (page: Page, name: string) =>
	isDesktop(page) && /tankstopp|fuel stop/i.test(name)
		? page.getByRole('dialog').getByRole('heading', { level: 2, name, exact: true })
		: page.getByRole('heading', { level: 1, name, exact: true });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
/** The stops in the history. */
const rows = (page: Page) =>
	isDesktop(page)
		? page.locator('tr.stop')
		: page.getByRole('main').locator('a[href^="/history/"]');
/** Where a stop's page stands. */
const stopPage = (page: Page) =>
	isDesktop(page) ? page.locator('dialog.beside') : page.getByRole('main');
/** From the stop's page to the history. */
const leaveStop = (page: Page) =>
	stopPage(page)
		.getByRole('button', { name: isDesktop(page) ? 'Schließen' : 'Zurück', exact: true })
		.click();
/** A month's number of stops and total. */
const monthSum = (page: Page, count: number, total: string) =>
	page.getByText(`${count} Stopps · ${isDesktop(page) ? `${total} CHF` : `CHF ${total}`}`);
/** A row of a stop's page: its label and what stands next to it. */
const cell = (page: Page, label: string) =>
	stopPage(page).getByRole('listitem').filter({ hasText: label });

/** Calls the API as the signed-in user, as another device of theirs would. */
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

/** A new vehicle that the app shows from now on. */
async function useNewVehicle(page: Page, name: string, currency = 'CHF'): Promise<string> {
	const made = await call(page, 'POST', '/vehicles', { name, fuel_type: 'petrol', currency });
	expect(made.status).toBe(201);
	await useVehicle(page, made.json.id);
	return made.json.id;
}
const useVehicle = async (page: Page, id: string) =>
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: id })).status).toBe(200);

/** Logs a stop: day, odometer (null: unknown), litres and what else differs. Returns its ID. */
async function log(
	page: Page,
	vehicle: string,
	day: string,
	km: number | null,
	litres: string,
	more: object = {}
): Promise<string> {
	const made = await call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${day}T12:00:00+01:00`,
		odometer_km: km === null ? null : String(km),
		volume_l: litres,
		price_entry: 'total',
		pump_total: '60.00',
		...more
	});
	expect(made.status, JSON.stringify(made.json)).toBe(201);
	return made.json.id;
}

/** The consumption of every row, or the reason why there is none, newest first. */
const pills = async (page: Page) =>
	(
		await rows(page)
			.locator(isDesktop(page) ? '.consumption .pill' : '.pill')
			.allTextContents()
	).map((text) => text.trim());

const DAY = 86_400_000;
/** 60 stops, one every four days from 1 January 2025: more than one page of the list. */
const many = Array.from({ length: 60 }, (_, i) => ({
	date: new Date(Date.UTC(2025, 0, 1) + i * 4 * DAY).toISOString().slice(0, 10),
	km: 10_000 + 500 * i,
	total: (60 + i / 10).toFixed(2)
}));
let manyVehicle = '';

test('history by month: states, paging with the totals of the server, scroll position', async ({
	page,
	guard
}) => {
	test.setTimeout(150_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops/);
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);

	await tab(page, 'Verlauf').click();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Fahrzeug' })).toBeVisible();
	await checkPage(page);

	const empty = await useNewVehicle(page, 'Kombi');
	await page.reload();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Tankstopp' })).toBeVisible();
	await expect(page.getByText('Erfasse den ersten Tankstopp für Kombi.')).toBeVisible();
	await checkPage(page);

	// Loading fails: said, and tried again on tap.
	await page.route('**/fuel-stops/months', (route) => route.fulfill({ status: 500 }));
	await page.reload();
	await expect(page.getByRole('alert')).toBeVisible();
	await checkPage(page);
	await page.unroute('**/fuel-stops/months');
	await button(page, 'Erneut versuchen').click();
	await expect(page.getByRole('heading', { level: 2, name: 'Noch kein Tankstopp' })).toBeVisible();

	manyVehicle = await useNewVehicle(page, 'Reisebus');
	expect(manyVehicle).not.toBe(empty);
	for (const { date, km, total } of many) {
		await log(page, manyVehicle, date, km, '35', { pump_total: total });
	}
	await page.reload();
	await expect(rows(page)).toHaveCount(50);
	await expect(rows(page).first()).toContainText(/65\.90\s+CHF/);
	await expect(rows(page).first()).toContainText('7.0 L/100 km');
	await expect(rows(page).first()).toContainText(
		isDesktop(page) ? /35\.00\s+1\.883/ : '35.00 L · 1.883 CHF/L'
	);
	await expect(rows(page).first()).toContainText('25. Aug.');
	await checkPage(page);

	// February is not loaded completely yet, but its header is right: the server counts.
	const inFebruary = many.filter(({ date }) => date.startsWith('2025-02'));
	const february = inFebruary.reduce((sum, { total }) => sum + Number(total), 0).toFixed(2);
	const month = isDesktop(page)
		? page.locator('tbody', { hasText: 'Februar 2025' })
		: page.locator('div', {
				has: page.getByRole('heading', { level: 2, name: 'Februar 2025', exact: true })
			});
	const header = month.filter({ has: monthSum(page, inFebruary.length, february) });
	const shownFebruary = () =>
		isDesktop(page)
			? month.locator('a').count()
			: month.last().locator('xpath=following-sibling::ul[1]').locator('a').count();
	await expect(header.last()).toBeVisible();
	expect(await shownFebruary()).toBeLessThan(inFebruary.length);

	// A page that cannot be loaded waits for a tap; afterwards scrolling loads by itself.
	await page.route('**/fuel-stops?before=*', (route) => route.fulfill({ status: 500 }));
	await button(page, 'Ältere laden').scrollIntoViewIfNeeded();
	await expect(page.getByRole('alert')).toContainText('vielleicht nicht aktuell');
	await expect(rows(page)).toHaveCount(50);
	await page.unroute('**/fuel-stops?before=*');
	await button(page, 'Ältere laden').click();
	await expect(rows(page)).toHaveCount(60);
	await expect(header.last()).toBeVisible();
	expect(await shownFebruary()).toBe(inFebruary.length);
	await expect(button(page, 'Ältere laden')).toHaveCount(0);
	await expect(rows(page).last()).toContainText('Erste Volltankung');
	await page.reload();
	await expect(rows(page)).toHaveCount(50);
	await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
	await expect(rows(page)).toHaveCount(60);

	// Into a stop and back: the same rows at the same place, with the button and the back gesture.
	const target = rows(page).nth(54);
	for (const back of [() => leaveStop(page), () => page.goBack()]) {
		await target.evaluate((row) => row.scrollIntoView({ block: 'center' }));
		const before = await page.evaluate(() => window.scrollY);
		expect(before).toBeGreaterThan(1000);
		await target.click();
		await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
		// The table stays where it is.
		await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(isDesktop(page) ? before : 0);
		await back();
		await expect(pageTitle(page, 'Verlauf')).toBeVisible();
		await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(before - 3);
		expect(await page.evaluate(() => window.scrollY)).toBeLessThan(before + 3);
		await expect(rows(page)).toHaveCount(60);
	}
	// The tab of the page that is open leads to its top and leaves the list as it is.
	if (!isDesktop(page)) {
		expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(1000);
		await tab(page, 'Verlauf').click();
		await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
		await expect(rows(page)).toHaveCount(60);
	}
	// Opened anew it starts at the top with one page.
	await tab(page, 'Übersicht').click();
	await tab(page, 'Verlauf').click();
	await expect(rows(page)).toHaveCount(50);
});

test('a stop with everything set, in another currency; links to stops of other vehicles', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops/);
	await signIn(page, newUsername, newPassword);
	const vehicle = await useNewVehicle(page, 'Motorrad');
	await log(page, vehicle, '2025-03-01', 1000, '10');
	const id = await log(page, vehicle, '2025-03-08', 1300, '12.5', {
		occurred_at: '2025-03-08T18:05:00-05:00',
		price_entry: 'unit',
		pump_total: undefined,
		pump_price_per_l: '1.799',
		coupon_per_l: '0.05',
		currency: 'EUR',
		fx_rate: '0.94',
		fuel_type: 'other',
		fuel_type_other: 'E85',
		station_name: 'Teststation Nord',
		station_lat: '1.5',
		station_lon: '-2.25',
		tags: ['Ferien', 'Autobahn'],
		note: 'Erste Zeile\nZweite Zeile'
	});
	const domestic = await log(page, vehicle, '2025-03-20', 1500, '8');

	await tab(page, 'Verlauf').click();
	await expect(rows(page)).toHaveCount(3);
	// The row in the stop's currency (the table: in the vehicle's, with the stop's as a label), the month in the vehicle's.
	await expect(rows(page).nth(1)).toContainText(
		isDesktop(page) ? /EUR.*20\.56\s+CHF/s : '21.87 EUR'
	);
	await expect(monthSum(page, 3, '140.56')).toBeVisible();
	await rows(page).nth(1).click();
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await expect(tab(page, 'Verlauf')).toHaveAttribute('aria-current', 'true');
	for (const [label, value] of [
		// As it was at the pump, not in the reader's time zone.
		['Datum und Uhrzeit', '08.03.2025, 18:05'],
		['Kilometerstand', /1['’]300 km/],
		['Liter', '12.50 L'],
		['Füllung', 'Voll getankt'],
		['Treibstoff', 'E85'],
		['Preis an der Säule', /Berechnet\s*22\.49 EUR/],
		['Literpreis an der Säule', '1.799 EUR'],
		['Rabatt pro Liter', '0.05 EUR'],
		// 12.5 x 0.05 = 0.625; with the amount paid, 21.87, it adds up to the total.
		['Rabatt', /Berechnet\s*0\.62 EUR/],
		['Bezahlter Preis', /Berechnet\s*21\.87 EUR/],
		['Bezahlter Literpreis', /Berechnet\s*1\.750 EUR/],
		['Wechselkurs', /Von Hand eingegeben\s*1 EUR = 0\.94 CHF/],
		['Bezahlt in CHF', /Berechnet\s*20\.56 CHF/],
		['Tankstelle', 'Teststation Nord'],
		['Koordinaten', '1.5 / -2.25'],
		['Tags', 'Ferien, Autobahn'],
		['Notiz', 'Erste Zeile\nZweite Zeile']
	] as const) {
		await expect(cell(page, label).filter({ hasText: value }), label).not.toHaveCount(0);
	}
	await expect(cell(page, 'Verbrauch')).toContainText('4.2 L/100 km');
	await checkPage(page);

	// In the vehicle's currency there is no rate; what is not set has no row.
	await page.goto(`/history/${domestic}`);
	await expect(cell(page, 'Bezahlter Preis')).toContainText('60.00 CHF');
	await expect(cell(page, 'Literpreis an der Säule')).toContainText('Berechnet');
	for (const label of [
		'Wechselkurs',
		'Tankstelle',
		'Notiz',
		'Rabatt pro Liter',
		'Effektiver Preis'
	]) {
		await expect(cell(page, label)).toHaveCount(0);
	}
	// Opened directly, "Back" leads to the history.
	await leaveStop(page);
	await expect(page).toHaveURL(/\/history$/);

	// A link to a stop of a vehicle that is not the active one.
	await useVehicle(page, manyVehicle);
	await page.goto(`/history/${id}`);
	await expect(cell(page, 'Fahrzeug')).toContainText('Motorrad');
	await expect(cell(page, 'Tankstelle')).toContainText('Teststation Nord');

	// Deleted elsewhere: the page explains it.
	expect((await call(page, 'DELETE', `/vehicles/${vehicle}/fuel-stops/${id}`)).status).toBe(204);
	await page.reload();
	await expect(
		page.getByText('Diesen Tankstopp gibt es nicht (mehr)', { exact: true })
	).toBeVisible();
	await checkPage(page);
	await page.getByRole('link', { name: 'Zum Verlauf', exact: true }).click();
	await expect(page).toHaveURL(/\/history$/);
	await expect(rows(page)).toHaveCount(50);

	// The server cannot be reached: not "gone", and a second try.
	await page.route(`**/fuel-stops/${domestic}`, (route) => route.abort());
	await page.goto(`/history/${domestic}`);
	await expect(page.getByRole('alert')).toBeVisible();
	await expect(page.getByText('Diesen Tankstopp gibt es nicht (mehr)')).toHaveCount(0);
	await page.unroute(`**/fuel-stops/${domestic}`);
	await button(page, 'Erneut versuchen').click();
	await expect(cell(page, 'Bezahlter Preis')).toContainText('60.00 CHF');
});

const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
/** In the middle of the window first: a forced click would hit the footer that lies over the switch. */
async function toggle(page: Page, name: string): Promise<void> {
	const row = page.getByRole('switch', { name, exact: true });
	const before = await row.isChecked();
	await row.evaluate((input) => input.scrollIntoView({ block: 'center' }));
	await row.click({ force: true });
	await expect(row).toBeChecked({ checked: !before });
}
const more = (page: Page) => page.locator('summary').click();
const save = (page: Page) => page.locator('.footer button[type=submit]').click();
const message = (page: Page) => page.locator('.messages');
const question = (page: Page) =>
	page.getByRole('dialog', { name: 'Änderungen verwerfen?', exact: true });

async function openEdit(page: Page, stop: string): Promise<void> {
	await page.goto(`/history/${stop}`);
	await button(page, 'Bearbeiten').click();
	await expect(pageTitle(page, 'Tankstopp bearbeiten')).toBeVisible();
}
/** Back on the stop's page after saving. */
async function expectSaved(page: Page): Promise<void> {
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await expect(message(page)).toContainText('Gespeichert');
}
/** The pills of the active vehicle's history, once they are as expected. */
async function expectPills(page: Page, expected: string[]): Promise<void> {
	await page.goto('/history');
	await expect.poll(() => pills(page)).toEqual(expected);
}

test('editing changes the consumption of the stops around it (C4 to C7)', async ({
	page,
	guard
}) => {
	test.setTimeout(150_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops/);
	await signIn(page, newUsername, newPassword);
	const first = 'Erste Volltankung';

	// C4: a full stop is flagged; the stretch that ends there has no value, the next one starts clean.
	const c4 = await useNewVehicle(page, 'C4');
	await log(page, c4, '2025-01-01', 10_000, '30');
	const flagged = await log(page, c4, '2025-01-10', 11_500, '40');
	await log(page, c4, '2025-01-20', 12_000, '35');
	await expectPills(page, ['7.0 L/100 km', '2.7 L/100 km', first]);
	await openEdit(page, flagged);
	await checkPage(page);
	await more(page);
	await toggle(page, 'Davor fehlt ein Tankstopp');
	await save(page);
	await expectSaved(page);
	await expect(page.getByText(/^Vor diesem Stopp fehlt ein Tankstopp/)).toBeVisible();
	await expect(cell(page, 'Tankstopp davor')).toContainText('Nicht erfasst');
	await expectPills(page, ['7.0 L/100 km', 'Stopp davor fehlt', first]);

	// C5: a partial fill is flagged; the full stop after it cannot be measured.
	const c5 = await useNewVehicle(page, 'C5');
	await log(page, c5, '2025-01-01', 10_000, '30');
	const partial = await log(page, c5, '2025-01-10', 10_900, '20');
	const after = await log(page, c5, '2025-01-20', 11_400, '30');
	await log(page, c5, '2025-01-30', 11_900, '35');
	await openEdit(page, partial);
	await toggle(page, 'Voll getankt');
	await more(page);
	await toggle(page, 'Davor fehlt ein Tankstopp');
	await save(page);
	await expectSaved(page);
	await expectPills(page, ['7.0 L/100 km', 'Nicht messbar', 'Teilfüllung', first]);
	await page.goto(`/history/${after}`);
	await expect(page.getByText(/^Seit dem letzten vollen Tank fehlt ein Tankstopp/)).toBeVisible();

	// C6: the odometer becomes unknown; the litres count in the stretch around it.
	const c6 = await useNewVehicle(page, 'C6');
	await log(page, c6, '2025-01-01', 10_000, '30');
	const unknown = await log(page, c6, '2025-01-10', 10_500, '40');
	await log(page, c6, '2025-01-20', 11_000, '45');
	await log(page, c6, '2025-01-30', 11_500, '35');
	await expectPills(page, ['7.0 L/100 km', '9.0 L/100 km', '8.0 L/100 km', first]);
	await openEdit(page, unknown);
	await more(page);
	await toggle(page, 'Kilometerstand unbekannt');
	await save(page);
	await expectSaved(page);
	await expect(cell(page, 'Kilometerstand')).toContainText('Unbekannt');
	await expectPills(page, ['7.0 L/100 km', '8.5 L/100 km', 'km-Stand unbekannt', first]);

	// C7: unknown as the first and as the last stop.
	const c7 = await useNewVehicle(page, 'C7');
	const oldest = await log(page, c7, '2025-01-01', 9_000, '30');
	await log(page, c7, '2025-01-10', 10_000, '40');
	await log(page, c7, '2025-01-20', 10_500, '35');
	const newest = await log(page, c7, '2025-01-30', 11_000, '35');
	for (const stop of [oldest, newest]) {
		await openEdit(page, stop);
		await more(page);
		await toggle(page, 'Kilometerstand unbekannt');
		await save(page);
		await expectSaved(page);
	}
	await expectPills(page, ['km-Stand unbekannt', '7.0 L/100 km', first, 'km-Stand unbekannt']);
});

test('the form of a stored stop: nothing gets lost, conflicts, leaving, location', async ({
	page,
	guard,
	context
}) => {
	test.setTimeout(180_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops/);
	await signIn(page, newUsername, newPassword);
	const vehicle = await useNewVehicle(page, 'Kleinwagen');
	await log(page, vehicle, '2025-04-01', 1000, '30');
	const id = await log(page, vehicle, '2025-04-10', 1500, '35', {
		occurred_at: '2025-04-10T18:05:42-05:00',
		coupon_per_l: '0.05',
		currency: 'EUR',
		fx_rate: '0.94',
		fuel_type: 'diesel',
		station_name: 'Teststation Nord',
		station_lat: '1.5',
		station_lon: '-2.25',
		tags: ['eins, zwei', 'drei'],
		note: 'Notiz'
	});
	await log(page, vehicle, '2025-04-20', 2000, '35');
	const path = `/vehicles/${vehicle}/fuel-stops/${id}`;
	const stored = async () => (await call(page, 'GET', path)).json;

	// Only one field changes: everything else stays as it was, also what the form does not show.
	const before = await stored();
	await page.goto('/history');
	await rows(page).nth(1).click();
	await button(page, 'Bearbeiten').click();
	await expect(pageTitle(page, 'Tankstopp bearbeiten')).toBeVisible();
	if (isDesktop(page)) await expect(field(page, 'Liter')).toBeFocused();
	else await expect(pageTitle(page, 'Tankstopp bearbeiten')).toBeFocused();
	// On the desktop the sidebar stays, and asks before it leads away.
	await expect(page.getByRole('navigation', { name: 'Hauptnavigation' })).toHaveCount(
		isDesktop(page) ? 1 : 0
	);
	await expect(field(page, 'Kurs: 1 EUR in CHF')).toHaveValue('0.94');
	await checkPage(page);
	const sent = page.waitForRequest((request) => request.method() === 'PUT');
	await field(page, 'Notiz').fill('Andere Notiz');
	await save(page);
	expect((await sent).postDataJSON()).not.toHaveProperty('fx_rate');
	await expectSaved(page);
	const saved = await stored();
	expect(saved).toEqual({
		...before,
		note: 'Andere Notiz',
		version: before.version + 1,
		updated_at: saved.updated_at
	});
	await expect(cell(page, 'Notiz')).toContainText('Andere Notiz');
	// The form's entry is gone: "Back" leads to the history.
	await leaveStop(page);
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await rows(page).nth(1).click();

	// Leaving without changes just leaves; with changes it asks, with the button and the back gesture.
	await button(page, 'Bearbeiten').click();
	await page.goBack();
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await button(page, 'Bearbeiten').click();
	await field(page, 'Liter').fill('36');
	for (const leave of [() => button(page, 'Abbrechen').click(), () => page.goBack()]) {
		await leave();
		await expect(question(page)).toBeVisible();
		// Under the sheet the footer stays dark below its white text.
		expect(
			await page.locator('.footer').evaluate((bar) => getComputedStyle(bar).backgroundImage)
		).toContain('linear-gradient');
		await checkPage(page);
		await question(page).getByRole('button', { name: 'Weiter bearbeiten', exact: true }).click();
		await expect(question(page)).toBeHidden();
		await expect(field(page, 'Liter')).toHaveValue('36');
	}
	await button(page, 'Abbrechen').click();
	await question(page).getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await expect(cell(page, 'Liter').filter({ hasText: '35.00 L' })).toHaveCount(1);
	await leaveStop(page);
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await rows(page).nth(1).click();

	// The odometer does not fit: both neighbours are named, and nothing is lost.
	await button(page, 'Bearbeiten').click();
	await field(page, 'Kilometerstand').fill('2500');
	await save(page);
	await expect(
		page.getByText(/^Muss zwischen 1['’]000 km .* und 2['’]000 km .* liegen/)
	).toBeVisible();
	await expect(field(page, 'Kilometerstand')).toHaveValue('2500');
	await field(page, 'Kilometerstand').fill('1600');

	// No connection: the values stay in the form. The answer of the second attempt gets lost too, but it arrived.
	await page.route(`**${path}`, (route) =>
		route.request().method() === 'PUT' ? route.abort() : route.continue()
	);
	await save(page);
	await expect(
		page.getByText(/^Keine Verbindung zum Server\. Deine Eingaben stehen/)
	).toBeVisible();
	await page.unroute(`**${path}`);
	await page.route(`**${path}`, async (route) => {
		if (route.request().method() !== 'PUT') return route.continue();
		await route.fetch();
		return route.abort();
	});
	await save(page);
	await expect.poll(async () => (await stored()).odometer_km).toBe('1600');
	await page.unroute(`**${path}`);
	await expect(
		page.getByText(/^Keine Verbindung zum Server\. Deine Eingaben stehen/)
	).toBeVisible();
	await save(page);
	await expectSaved(page);
	await expect(cell(page, 'Kilometerstand')).toContainText(/1['’]600 km/);

	// Changed on another device meanwhile: merged field by field, both sides named.
	const elsewhere = async (change: object) => {
		const now = await stored();
		const put = await call(page, 'PUT', path, {
			version: now.version,
			occurred_at: now.occurred_at,
			odometer_km: now.odometer_km,
			is_full: now.is_full,
			missed_previous: now.missed_previous,
			volume_l: now.volume_l,
			price_entry: 'total',
			pump_total: now.pump_total,
			coupon_per_l: now.coupon_per_l,
			paid_entry: 'calculated',
			currency: now.currency,
			fuel_type: now.fuel_type,
			station_name: now.station_name,
			station_lat: now.station_lat,
			station_lon: now.station_lon,
			tags: now.tags,
			note: now.note,
			...change
		});
		expect(put.status, JSON.stringify(put.json)).toBe(200);
	};
	await button(page, 'Bearbeiten').click();
	await field(page, 'Liter').fill('37');
	await field(page, 'Tankstelle').fill('Teststation Süd');
	await elsewhere({ volume_l: '38', note: 'Von anderswo', station_lat: '3', station_lon: '4' });
	await save(page);
	await expect(page.getByText(/^Der Tankstopp wurde inzwischen an anderer Stelle/)).toBeVisible();
	await expect(cell(page, 'Liter').filter({ hasText: 'noch deine Eingabe' })).toContainText(
		'Gespeichert ist jetzt: 38.00 L.'
	);
	await expect(cell(page, 'Notiz').filter({ hasText: 'Steht so auch' })).toContainText(
		'Gespeichert ist jetzt: Von anderswo.'
	);
	await expect(cell(page, 'Koordinaten').filter({ hasText: 'Steht so auch' })).toContainText(
		'3 / 4'
	);
	await expect(field(page, 'Liter')).toHaveValue('37');
	await expect(field(page, 'Notiz')).toHaveValue('Von anderswo');
	await checkPage(page);
	await save(page);
	await expectSaved(page);
	expect(await stored()).toMatchObject({
		volume_l: '37',
		note: 'Von anderswo',
		station_name: 'Teststation Süd',
		station_lat: '3',
		station_lon: '4',
		fx_rate: '0.94'
	});
	// The other way: drop one's own input.
	await button(page, 'Bearbeiten').click();
	await field(page, 'Liter').fill('30');
	await elsewhere({ volume_l: '39' });
	await save(page);
	await button(page, 'Aktuelle Werte übernehmen').click();
	await expect(field(page, 'Liter')).toHaveValue('39');
	await button(page, 'Abbrechen').click();
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await expect(cell(page, 'Liter').filter({ hasText: '39.00 L' })).toHaveCount(1);

	// The location: asked for on the tap only, refused first, then allowed, then removed.
	await button(page, 'Bearbeiten').click();
	const place = button(page, 'Meinen Standort verwenden');
	await context.clearPermissions();
	await place.click();
	await expect(page.getByText(/^Der Browser gibt den Standort nicht frei/)).toBeVisible();
	await expect(cell(page, 'Koordinaten')).toContainText('3 / 4');
	await checkPage(page);
	// Safari keeps a refusal until the page is loaded again.
	await button(page, 'Abbrechen').click();
	await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	await context.grantPermissions(['geolocation']);
	await context.setGeolocation({ latitude: 12.34567891, longitude: -45.5 });
	await page.reload();
	await button(page, 'Bearbeiten').click();
	await place.click();
	await expect(cell(page, 'Koordinaten')).toContainText('12.345679 / -45.5');
	await expect(page.getByText(/^Der Browser gibt den Standort nicht frei/)).toHaveCount(0);
	await save(page);
	await expectSaved(page);
	expect(await stored()).toMatchObject({ station_lat: '12.345679', station_lon: '-45.5' });
	await button(page, 'Bearbeiten').click();
	await button(page, 'Koordinaten entfernen').click();
	await expect(cell(page, 'Koordinaten')).toContainText('Keine');
	await save(page);
	await expectSaved(page);
	expect(await stored()).toMatchObject({ station_lat: null, station_lon: null });

	// Small windows and very large text: list, page, form and question.
	const before2 = page.viewportSize();
	for (const [width, height, text] of [
		[320, 568, '100%'],
		[375, 667, '200%'],
		[320, 568, '200%']
	] as const) {
		await page.setViewportSize({ width, height });
		const size = () =>
			page.evaluate((value) => {
				document.documentElement.style.fontSize = value;
			}, text);
		const what = `at ${width}, text ${text}`;
		await page.goto('/history');
		await expect(rows(page)).toHaveCount(3);
		await size();
		await expectNoOverflow(page, `history ${what}`);
		await checkPage(page);
		await rows(page).nth(1).click();
		await expect(cell(page, 'Tankstelle')).toBeVisible();
		await expectNoOverflow(page, `stop ${what}`);
		await checkPage(page);
		await button(page, 'Bearbeiten').click();
		await expect(place).toBeVisible();
		await expectNoOverflow(page, `form ${what}`);
		await checkPage(page);
		await field(page, 'Notiz').fill('Neu');
		await button(page, 'Abbrechen').click();
		await expect(question(page)).toBeVisible();
		await expectNoOverflow(page, `question ${what}`);
		await question(page).getByRole('button', { name: 'Verwerfen', exact: true }).click();
		await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	}
	if (before2) await page.setViewportSize(before2);

	// Deleted elsewhere while the form is open.
	await page.goto(`/history/${id}`);
	await button(page, 'Bearbeiten').click();
	await field(page, 'Notiz').fill('Zu spät');
	expect((await call(page, 'DELETE', path)).status).toBe(204);
	await save(page);
	await expect(
		page.getByText('Diesen Tankstopp gibt es nicht (mehr)', { exact: true })
	).toBeVisible();
});

test('deleting with undo, a refused undo, and read-only members', async ({ page, guard }) => {
	test.setTimeout(150_000);
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops/);
	await signIn(page, newUsername, newPassword);
	const vehicle = await useNewVehicle(page, 'Lieferwagen');
	await log(page, vehicle, '2025-05-01', 10_000, '30');
	const id = await log(page, vehicle, '2025-05-10', 10_500, '35');
	await log(page, vehicle, '2025-05-20', 11_000, '35');
	const undo = message(page).getByRole('button', { name: 'Rückgängig', exact: true });
	const gap = page.getByRole('dialog', { name: 'War das ein echter Tankstopp?', exact: true });
	const answer = (name: string) => gap.getByRole('button', { name, exact: true }).click();
	const whole = ['7.0 L/100 km', '7.0 L/100 km', 'Erste Volltankung'];

	await tab(page, 'Verlauf').click();
	await expect(monthSum(page, 3, '180.00')).toBeVisible();
	// The newest one: no question, at once.
	await rows(page).first().click();
	await button(page, 'Löschen').click();
	await expect(rows(page)).toHaveCount(2);
	await undo.click();
	await expect.poll(() => pills(page)).toEqual(whole);

	// Between two full tanks its litres would be missing: asked first, and nothing happens on "Cancel" and "Back".
	await rows(page).nth(1).click();
	for (const cancel of [() => answer('Abbrechen'), () => page.goBack()]) {
		await button(page, 'Löschen').click();
		await expect(gap).toBeVisible();
		await expect(gap).toContainText('Gefuel kann diese Strecke beim Verbrauch auslassen');
		await checkPage(page);
		await cancel();
		await expect(gap).toBeHidden();
		await expect(button(page, 'Löschen')).toBeFocused();
	}
	// A real one, with the next stop changed on another device while the question is open: asked again.
	await button(page, 'Löschen').click();
	await expect(gap).toBeVisible();
	const next = (await call(page, 'GET', `/vehicles/${vehicle}/fuel-stops`)).json.stops[0];
	const edited = await call(page, 'PUT', `/vehicles/${vehicle}/fuel-stops/${next.id}`, {
		version: next.version,
		occurred_at: next.occurred_at,
		odometer_km: next.odometer_km,
		is_full: next.is_full,
		missed_previous: next.missed_previous,
		volume_l: next.volume_l,
		price_entry: 'total',
		pump_total: next.pump_total,
		paid_entry: 'calculated',
		currency: next.currency,
		note: 'Von anderswo'
	});
	expect(edited.status, JSON.stringify(edited.json)).toBe(200);
	await answer('Ja, löschen und Strecke auslassen');
	await expect(gap.getByRole('alert')).toContainText('Der Stopp danach wurde inzwischen geändert');
	await answer('Ja, löschen und Strecke auslassen');
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await expect(message(page)).toContainText('Tankstopp vom 10.05.2025 gelöscht.');
	await expect.poll(() => pills(page)).toEqual(['Stopp davor fehlt', 'Erste Volltankung']);
	// Undo brings back the stop and takes the mark away.
	await undo.click();
	await expect.poll(() => pills(page)).toEqual(whole);

	// Entered twice: just deleted. The history, with the totals and the consumption without it, and the way back.
	await rows(page).nth(1).click();
	await button(page, 'Löschen').click();
	await answer('Nein, nur löschen');
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await expect(rows(page)).toHaveCount(2);
	await expect(message(page)).toContainText('Tankstopp vom 10.05.2025 gelöscht.');
	await expect(monthSum(page, 2, '120.00')).toBeVisible();
	await expect.poll(() => pills(page)).toEqual(['3.5 L/100 km', 'Erste Volltankung']);
	await checkPage(page);
	await undo.click();
	await expect(message(page)).toContainText('Der Tankstopp ist wieder da.');
	await expect(rows(page)).toHaveCount(3);
	await expect(monthSum(page, 3, '180.00')).toBeVisible();
	await expect.poll(() => pills(page)).toEqual(whole);

	// The message goes after its time; one tap on the back gesture leads to the tab before, not to the deleted stop.
	await page.goto(`/history/${id}`);
	await button(page, 'Löschen').click();
	await answer('Nein, nur löschen');
	await expect(pageTitle(page, 'Verlauf')).toBeVisible();
	await expect(undo).toBeVisible();
	// The message waits while the mouse is on it, and it opens where the button was.
	await page.mouse.move(1, 1);
	await page.waitForTimeout(8000);
	await expect(undo).toBeVisible();
	await expect(undo).toBeHidden({ timeout: 5000 });
	expect((await call(page, 'POST', `/vehicles/${vehicle}/fuel-stops/${id}/restore`)).status).toBe(
		200
	);

	// Undo is refused when the stop no longer fits: said with both neighbours, and it stays deleted.
	await page.goto(`/history/${id}`);
	await button(page, 'Löschen').click();
	await answer('Nein, nur löschen');
	await expect(undo).toBeVisible();
	await log(page, vehicle, '2025-05-05', 10_800, '20');
	await undo.click();
	await expect(message(page)).toContainText(/bleibt gelöscht.*10['’]500 km.*passt nicht mehr/);
	await expect(message(page)).toContainText(/10['’]800 km.*11['’]000 km/);
	await expect(rows(page)).toHaveCount(3);
	await checkPage(page);

	// The server cannot be reached: the stop stays, and a second try works.
	await page.goto('/history');
	await rows(page).first().click();
	await page.route('**/fuel-stops/*', (route) =>
		route.request().method() === 'DELETE' ? route.abort() : route.continue()
	);
	await button(page, 'Löschen').click();
	await expect(page.getByRole('alert')).toBeVisible();
	await page.unroute('**/fuel-stops/*');
	await button(page, 'Löschen').click();
	await expect(rows(page)).toHaveCount(2);

	// Read-only: the same pages without anything to change, for someone the vehicle is shared with.
	const borrowed = await call(page, 'POST', '/vehicles', {
		name: 'Leihwagen',
		fuel_type: 'petrol'
	});
	expect(borrowed.status).toBe(201);
	const tokenOf = async (path: string, body: object) =>
		new URL((await call(page, 'POST', path, body)).json.link).hash.slice(1);
	const account = await tokenOf('/invitations', { note: null });
	const links = [
		await tokenOf(`/vehicles/${vehicle}/invitations`, { role: 'read_only' }),
		await tokenOf(`/vehicles/${borrowed.json.id}/invitations`, { role: 'read_only' })
	];
	const owner = await page.context().cookies();
	await dropSession(page);
	await page.goto('/login');
	await expect(pageTitle(page, 'Anmelden')).toBeVisible();
	const reader = { username: 'reader', password: 'a long sentence for the reader' };
	expect(
		(await call(page, 'POST', '/invitations/accept', { token: account, ...reader })).status
	).toBe(200);
	for (const token of links) {
		expect((await call(page, 'POST', '/invitations/join', { token })).status).toBe(200);
	}
	await useVehicle(page, vehicle);
	await page.goto('/history');
	await expect(rows(page)).toHaveCount(2);
	await expect(tab(page, 'Tankstopp erfassen')).toHaveAttribute('aria-disabled', 'true');
	await rows(page).first().click();
	await expect(page.getByText('Du kannst dieses Fahrzeug nur ansehen.')).toBeVisible();
	await expect(button(page, 'Bearbeiten')).toHaveCount(0);
	await expect(button(page, 'Löschen')).toHaveCount(0);
	await checkPage(page);
	await useVehicle(page, borrowed.json.id);
	await page.goto('/history');
	await expect(page.getByText(/Du kannst dieses Fahrzeug nur ansehen\.$/)).toBeVisible();
	await expect(
		page.getByRole('main').getByRole('link', { name: 'Tankstopp erfassen' })
	).toHaveCount(0);
	await page.context().addCookies(owner);

	// In English.
	await useVehicle(page, vehicle);
	await tab(page, 'Mehr').click();
	if (isDesktop(page))
		await page.getByRole('radio', { name: 'English', exact: true }).check({ force: true });
	else await page.getByRole('button', { name: 'English', exact: true }).click();
	await page
		.getByRole('navigation', { name: 'Main navigation' })
		.getByRole('link', { name: 'History', exact: true })
		.click();
	const both = page.getByText(isDesktop(page) ? '2 stops · 120.00 CHF' : '2 stops · CHF 120.00');
	await expect(both).toBeVisible();
	await expect(
		page.getByRole(isDesktop(page) ? 'rowheader' : 'heading', { name: 'May 2025' })
	).toBeVisible();
	await expect(rows(page).last()).toContainText('First full tank');
	await rows(page).last().click();
	await expect(pageTitle(page, 'Fuel stop')).toBeVisible();
	await expect(cell(page, 'Odometer')).toContainText('10,000 km');
	await checkPage(page);
	await button(page, 'Edit').click();
	await expect(pageTitle(page, 'Edit fuel stop')).toBeVisible();
	await more(page);
	await expect(button(page, 'Use my location')).toBeVisible();
	await field(page, 'Note').fill('Test');
	await button(page, 'Cancel').click();
	await page.getByRole('dialog').getByRole('button', { name: 'Discard', exact: true }).click();
	await button(page, 'Delete').click();
	await expect(message(page)).toContainText('deleted.');
	await message(page).getByRole('button', { name: 'Undo', exact: true }).click();
	await expect(message(page)).toContainText('The fuel stop is back.');
	await expect(both).toBeVisible();
});
