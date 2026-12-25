import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { ask, freshInstance, signedIn } from './totp-flow.ts';
import { newPassword, newUsername } from './flow.ts';
import { workbook, type Value } from './workbook.ts';

/**
 * The import of a spreadsheet, as a person goes through it: the file is read by the app's worker under the real CSP, the rest is
 * the pages and the server together. What is recognised, asked and calculated is in src/lib/import/*.test.ts, what the server
 * refuses in backend/crates/gefuel/tests/imports.rs. The phone has one page per thing, the desktop the table and two columns.
 */

const XLSX = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
const HEAD = ['Datum', 'km-Stand', 'Tageskm', 'Liter', 'CHF/L', 'Bezahlt', 'Bemerkung'];

/** A stop on the 10th of each month of 2025, 500 km apart; the first ones have the rows 3, 4, ... of the sheet. */
const months = (count: number): Value[][] =>
	Array.from({ length: count }, (_, i) => {
		const [litres, price] = [30 + i / 2, 1.7 + i / 100];
		const day = `2025-${String(i + 1).padStart(2, '0')}-10`;
		const paid = Math.round(litres * price * 100) / 100;
		return [day, 10500 + 500 * i, 500, litres, Number(price.toFixed(2)), paid, null];
	});
const START: Value[] = ['2024-12-20', 10000, null, null, null, null, 'Tank war voll'];

const button = (page: Page, name: string | RegExp) =>
	page.getByRole('button', { name, exact: typeof name === 'string' });
const title = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const select = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });

async function choose(page: Page, name: string, content: Buffer, mimeType = XLSX): Promise<void> {
	await page.locator('input[type=file]').setInputFiles({ name, mimeType, buffer: content });
	await expect(title(page, 'Fahrzeuge')).toBeVisible();
}

/** From the vehicles to what comes after the questions: nothing else to choose. */
async function throughColumns(page: Page): Promise<void> {
	await button(page, 'Weiter').click();
	await expect(title(page, 'Spalten')).toBeVisible();
	await button(page, 'Weiter').click();
	await expect(title(page, 'Kurz gefragt')).toBeVisible();
	await page.getByRole('radio', { name: 'Ja, immer' }).check({ force: true });
	await button(page, 'Weiter').click();
}

const WIDE = 'on the desktop the columns are chosen in the table';
const PHONE = 'a whole import on the phone, and its undo';

test.beforeEach(async ({ page }, { title: name }) => {
	test.skip(isDesktop(page) !== (name === WIDE), 'the desktop has its own test');
	// The first test signs in for the first time, the others as the one it made.
	if (name === WIDE || name === PHONE) await freshInstance(page);
	else await signedIn(page, newUsername, newPassword);
});

test(PHONE, async ({ page }) => {
	const rows = months(12);
	// Typed wrong: 1300 instead of 13000.
	rows[5][1] = 1300;
	const total: Value[] = ['Summe', null, 6000, 393, null, null, null];

	// Nobody has to make a vehicle first.
	await page.getByRole('link', { name: 'Aus einer Tabelle importieren', exact: true }).click();
	await expect(title(page, 'Importieren')).toBeVisible();
	await checkPage(page);
	await choose(
		page,
		'tankbuch.xlsx',
		workbook({ Kombi: [HEAD, START, ...rows, [], total], Notizen: [['Ideen'], ['Dachbox']] })
	);

	// The sheet with stops is a new vehicle, the other one stays out. Its fuel is asked for.
	await expect(title(page, 'Fahrzeuge')).toBeFocused();
	await expect(page.getByText('12 Tankstopps, 2025', { exact: true })).toBeVisible();
	await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Kombi');
	await expect(page.getByText('ausgelassen', { exact: true })).toBeVisible();
	await button(page, 'Weiter').click();
	await expect(select(page, 'Treibstoff')).toBeFocused();
	await select(page, 'Treibstoff').selectOption('petrol');
	await checkPage(page);
	await expectNoOverflow(page, 'the vehicles');
	await button(page, 'Weiter').click();

	// Every column has a field, with some of its values.
	await expect(title(page, 'Spalten')).toBeVisible();
	await expect(select(page, 'Feld für „km-Stand“')).toHaveValue('odometer');
	await expect(select(page, 'Feld für „Tageskm“')).toHaveValue('trip_a');
	await expect(select(page, 'Feld für „Bezahlt“')).toHaveValue('paid');
	await expect(page.getByText('✓ Kilometerstand')).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'the columns');
	await button(page, 'Weiter').click();

	// What the file does not say, and only that.
	await expect(title(page, 'Kurz gefragt')).toBeVisible();
	await expect(page.getByText('Wie ist das Datum geschrieben?')).toHaveCount(0);
	await button(page, 'Weiter').click();
	await expect(page.getByRole('alert')).toHaveText('Bitte beantworte die Fragen.');
	await page.getByRole('radio', { name: 'Ja, immer' }).check({ force: true });
	await checkPage(page);
	await button(page, 'Weiter').click();

	// The wrong reading has to be settled.
	await expect(title(page, 'Prüfen')).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Kilometerstand passt nicht' })).toBeVisible();
	await expect(button(page, 'Weiter · noch 1 zu klären')).toBeDisabled();
	// Nothing else is asked while the reading is wrong.
	await expect(page.getByText('Ungewöhnlicher Verbrauch')).toHaveCount(0);
	await checkPage(page);
	await expectNoOverflow(page, 'the rows');
	await button(page, /^Zeile 8 /)
		.first()
		.click();
	await expect(page.getByRole('heading', { level: 2, name: 'Zeile 8' })).toBeVisible();
	await expect(page.getByRole('row', { name: /^7 · 10\.05\.2025/ })).toContainText('500');
	await checkPage(page);
	await expectNoOverflow(page, 'one row');
	// The phone's own way back leads to the list, and the focus to the row.
	await page.goBack();
	await expect(button(page, /^Zeile 8 /).first()).toBeFocused();
	await button(page, /^Zeile 8 /)
		.first()
		.click();
	await page.getByRole('textbox', { name: 'Kilometerstand', exact: true }).fill('13000');
	await button(page, 'Übernehmen').click();
	await expect(page.getByText('Deine Antwort: Kilometerstand: 13000')).toBeVisible();
	await button(page, 'Prüfen').click();
	await expect(page.getByText('Alle 12 Zeilen sind geklärt.')).toBeVisible();
	await button(page, 'Weiter').click();

	// The sums, with the way from the purchase because the note says that the tank was full.
	await expect(title(page, 'Stimmt das?')).toBeVisible();
	const full = page.getByRole('switch', { name: 'Tank war beim Kauf voll' });
	await expect(full).toBeChecked();
	const value = (name: string) => page.locator('dl > div').filter({ hasText: name }).locator('dd');
	await expect(value('Kilometer')).toHaveText(/^6.000$/);
	await expect(value('Liter')).toHaveText(/^393/);
	await expect(value('L/100 km')).toHaveText(/^6[.,]55$/);
	await full.uncheck({ force: true });
	await expect(value('Kilometer')).toHaveText(/^5.500$/);
	await full.check({ force: true });
	await checkPage(page);
	await expectNoOverflow(page, 'the summary');

	// Leaving would lose it all: it is asked first.
	await page
		.getByRole('navigation', { name: 'Hauptnavigation' })
		.getByRole('link', { name: 'Übersicht', exact: true })
		.click();
	await expect(page.getByRole('dialog', { name: 'Import verlassen?' })).toBeVisible();
	await checkPage(page);
	await button(page, 'Weitermachen').click();
	await button(page, '12 Tankstopps importieren').click();

	await expect(title(page, 'Importiert')).toBeVisible();
	await expect(page.getByRole('heading', { name: '12 Tankstopps sind da' })).toBeVisible();
	await expect(page.getByText('Kombi (neu): 12')).toBeVisible();
	await checkPage(page);
	// Trip A is hidden in the form of whoever chose nothing.
	await button(page, 'Einblenden').click();
	await expect(page.getByText('Die Felder stehen jetzt in deinem Formular.')).toBeVisible();
	expect((await ask(page.context(), '/me', undefined, 'GET')).form_fields.fuel_stop).toEqual({
		trip_a: 'form'
	});
	const [made] = await ask(page.context(), '/vehicles', undefined, 'GET');
	expect(made).toMatchObject({
		name: 'Kombi',
		purchase_odometer_km: '10000',
		purchase_full_tank: true
	});

	await button(page, 'Zum Verlauf').click();
	await expect(title(page, 'Verlauf')).toBeVisible();
	await expect(page.getByRole('link', { name: /10\. Dez/ }).first()).toBeVisible();

	// Later, from the list of imports: the vehicle goes with it.
	await page.goto('/settings/import');
	await button(page, /^Rückgängig: Import vom/).click();
	const question = page.getByRole('dialog', { name: /^Import vom .* rückgängig machen\?$/ });
	await expect(question).toContainText('12 Tankstopps werden gelöscht.');
	await expect(question).toContainText('Das Fahrzeug wird mitgelöscht.');
	await checkPage(page);
	await question.getByRole('button', { name: 'Import rückgängig machen' }).click();
	await expect(page.getByText('Der Import ist rückgängig gemacht.')).toBeVisible();
	await expect(page.getByText('rückgängig gemacht', { exact: true })).toBeVisible();
	await expect.poll(() => ask(page.context(), '/vehicles', undefined, 'GET')).toEqual([]);
});

test(
	'a row the server refuses comes back with its reason',
	{ tag: '@one-size' },
	async ({ page, guard }) => {
		guard.allowFailedLoad(/^\/api\/v1\/imports$/);
		const vehicle = await ask(page.context(), '/vehicles', {
			name: 'Kombi',
			fuel_type: 'petrol',
			currency: 'CHF'
		});
		await page.goto('/settings/import');
		await choose(page, 'kombi.xlsx', workbook({ Kombi: [HEAD, ...months(4)] }));
		// The vehicle of the same name is chosen.
		await expect(select(page, 'Importieren in')).toHaveValue(vehicle.id);
		await throughColumns(page);
		await expect(title(page, 'Stimmt das?')).toBeVisible();

		// Meanwhile somebody logs a stop that row 3 does not fit to.
		await ask(page.context(), `/vehicles/${vehicle.id}/fuel-stops`, {
			occurred_at: '2025-02-20T08:00:00+01:00',
			odometer_km: '10800',
			volume_l: '12',
			price_entry: 'total',
			pump_total: '20'
		});
		const refused = page.waitForResponse(
			(answer) => answer.url().endsWith('/api/v1/imports') && answer.status() === 422
		);
		await button(page, '4 Tankstopps importieren').click();
		await refused;
		await expect(title(page, 'Prüfen')).toBeVisible();
		await expect(page.getByRole('alert')).toContainText('Nichts wurde importiert');
		await expect(page.getByRole('heading', { name: 'Kilometerstand passt nicht' })).toBeVisible();
		await expect(button(page, /^Zeile 3 /).first()).toContainText('stehen in Gefuel 10');
		await checkPage(page);
		const list = `/vehicles/${vehicle.id}/fuel-stops`;
		expect((await ask(page.context(), list, undefined, 'GET')).stops).toHaveLength(1);

		// Left out, the rest goes in.
		await button(page, 'Zeile auslassen').first().click();
		await button(page, 'Weiter').click();
		await expect(title(page, 'Stimmt das?')).toBeVisible();
		await button(page, '3 Tankstopps importieren').click();
		await expect(page.getByRole('heading', { name: '3 Tankstopps sind da' })).toBeVisible();
		expect((await ask(page.context(), list, undefined, 'GET')).stops).toHaveLength(4);
	}
);

test(
	'a CSV into a vehicle that has some of its stops already',
	{ tag: '@one-size' },
	async ({ page }) => {
		const vehicle = await ask(page.context(), '/vehicles', {
			name: 'Roller',
			fuel_type: 'petrol',
			vehicle_kind: 'moped',
			currency: 'CHF'
		});
		await ask(page.context(), `/vehicles/${vehicle.id}/fuel-stops`, {
			occurred_at: '2025-04-03T08:00:00+02:00',
			odometer_km: '100',
			volume_l: '4.1',
			price_entry: 'total',
			pump_total: '7.38'
		});
		const csv =
			'Datum;Kilometerstand;Liter;Bezahlt\r\n03/04/2025;100;4,1;7,38\r\n05/06/2025;300;4,4;7,92\r\n07/08/2025;500;4,2;7,56\r\n';
		await page.goto('/settings/import');
		await choose(page, 'roller.csv', Buffer.from(csv), 'text/csv');
		// The file does not say where it belongs.
		await button(page, 'Weiter').click();
		await expect(select(page, 'Importieren in')).toBeFocused();
		await select(page, 'Importieren in').selectOption({ label: 'Roller' });
		await button(page, 'Weiter').click();
		await expect(title(page, 'Spalten')).toBeVisible();
		await button(page, 'Weiter').click();
		// 3 April or 4 March: nobody but the person knows.
		await expect(page.getByText('Beispiel: 03/04/2025')).toBeVisible();
		await page.getByRole('radio', { name: 'Tag, Monat, Jahr' }).check({ force: true });
		await page.getByRole('radio', { name: 'Ja, immer' }).check({ force: true });
		await button(page, 'Weiter').click();
		await expect(title(page, 'Prüfen')).toBeVisible();
		await expect(page.getByText('Roller: Zeile 2 steht mit gleichem Datum')).toBeVisible();
		await button(page, 'Weiter').click();
		await button(page, '2 Tankstopps importieren').click();
		await expect(page.getByText('Roller: 2', { exact: true })).toBeVisible();
	}
);

test(
	'two sheets become two vehicles, and a stop abroad keeps what was paid',
	{ tag: '@one-size' },
	async ({ page }) => {
		// Row 3 was in euros: the sheet holds the price converted, the note the real one.
		const abroad = months(4);
		abroad[1] = ['2025-02-10', 11000, 500, 30, 1.6430712, 49.3, 'Ferien, 1,749 EUR/L'];
		await page.goto('/settings/import');
		await choose(
			page,
			'beide.xlsx',
			workbook({ Reisewagen: [HEAD, ...abroad], Zweitwagen: [HEAD, ...months(3)] })
		);
		const fuels = select(page, 'Treibstoff');
		await expect(fuels).toHaveCount(2);
		await fuels.nth(0).selectOption('petrol');
		await fuels.nth(1).selectOption('diesel');
		// The same columns: chosen once for both.
		await throughColumns(page);
		await expect(title(page, 'Prüfen')).toBeVisible();
		await expect(page.getByRole('heading', { name: 'Andere Währung?' })).toBeVisible();
		await button(page, 'Währung wählen').click();
		await expect(
			page.getByRole('heading', { level: 2, name: 'Reisewagen, Zeile 3' })
		).toBeVisible();
		await expect(page.getByLabel('Bezahlt in', { exact: true })).toHaveValue('EUR');
		const price = page.getByLabel('Preis pro Liter in dieser Währung', { exact: true });
		await expect(price).toHaveValue('1.749');
		await checkPage(page);
		await button(page, 'Währung übernehmen').click();
		await expect(page.getByText('Deine Antwort: bezahlt in EUR')).toBeVisible();
		await button(page, 'Prüfen').click();
		await button(page, 'Weiter').click();
		await button(page, '7 Tankstopps importieren').click();
		await expect(page.getByText('Reisewagen (neu): 4 · Zweitwagen (neu): 3')).toBeVisible();

		const vehicles: { id: string; name: string; fuel_type: string }[] = await ask(
			page.context(),
			'/vehicles',
			undefined,
			'GET'
		);
		const stopsOf = async (name: string) => {
			const id = vehicles.find((vehicle) => vehicle.name === name)?.id;
			return (await ask(page.context(), `/vehicles/${id}/fuel-stops`, undefined, 'GET')).stops;
		};
		expect(vehicles.find(({ name }) => name === 'Zweitwagen')?.fuel_type).toBe('diesel');
		expect(await stopsOf('Zweitwagen')).toHaveLength(3);
		const stops: { local_date: string }[] = await stopsOf('Reisewagen');
		expect(stops).toHaveLength(4);
		// 30 l at 1.749 are 52.47 EUR; 49.30 CHF were paid for them.
		expect(stops.find(({ local_date }) => local_date === '2025-02-10')).toMatchObject({
			currency: 'EUR',
			pump_price_per_l: '1.749',
			paid_total: '52.47',
			paid_total_vehicle: '49.30',
			fx_source: 'manual',
			fx_rate: '0.93958452'
		});
	}
);

test.describe('with the service worker', { tag: '@one-size' }, () => {
	test.use({ serviceWorkers: 'allow' });

	test('without a connection the file is read, and the check waits', async ({
		page,
		context,
		guard
	}) => {
		guard.allowFailedLoad(/^\/api\/v1\//, /^\/_app\/version\.json$/);
		await page.evaluate(() => navigator.serviceWorker.ready);
		await page.goto('/settings/import');
		await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
		await expect(button(page, 'Datei auswählen')).toBeVisible();
		await context.setOffline(true);
		// The program that reads the file comes from the copy of the app on the device.
		await choose(page, 'bus.xlsx', workbook({ Bus: [HEAD, ...months(3)] }));
		await select(page, 'Treibstoff').selectOption('diesel');
		await throughColumns(page);
		await expect(page.getByRole('alert')).toContainText('Keine Verbindung.');
		await expect(page.getByRole('radio', { name: 'Ja, immer' })).toBeChecked();
		await context.setOffline(false);
		await button(page, 'Weiter').click();
		await expect(title(page, 'Stimmt das?')).toBeVisible();
		await expect(button(page, '3 Tankstopps importieren')).toBeEnabled();
	});
});

test(WIDE, async ({ page }) => {
	const rows = months(12);
	rows[5][1] = 1300;
	await page.goto('/settings');
	await page
		.getByRole('navigation', { name: 'Mehr', exact: true })
		.getByRole('link', { name: 'Importieren', exact: true })
		.click();
	await choose(page, 'tankbuch.xlsx', workbook({ Kombi: [HEAD, START, ...rows] }));
	await select(page, 'Treibstoff').selectOption('petrol');
	await checkPage(page);
	await button(page, 'Weiter').click();

	// The table is the choice: a field in the head of every column, over real rows.
	const table = page.getByRole('region', { name: 'Tabelle „Kombi“' });
	await expect(table.getByRole('combobox')).toHaveCount(HEAD.length);
	await expect(table).toContainText('Startzeile');
	await checkPage(page);
	// The table may be wider than its card and scrolls in it; the page does not.
	expect(
		await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
	).toBeLessThanOrEqual(0);
	// With the keyboard from column to column; a letter chooses.
	const liters = select(page, 'Feld für „Liter“');
	await select(page, 'Feld für „Tageskm“').focus();
	await page.keyboard.press('Tab');
	await expect(liters).toBeFocused();
	await liters.selectOption('off');
	await expect(page.getByText('Liter fehlt')).toBeVisible();
	await button(page, 'Weiter').click();
	await expect(page.getByRole('alert').first()).toContainText(
		'Wähle zuerst eine Spalte für: Liter.'
	);
	await liters.selectOption('volume');
	await button(page, 'Weiter').click();
	await page.getByRole('radio', { name: 'Ja, immer' }).focus();
	await page.keyboard.press('Space');
	await button(page, 'Weiter').press('Enter');

	// List and row side by side.
	await expect(title(page, 'Prüfen')).toBeVisible();
	const entry = button(page, /^Zeile 8 /).first();
	await entry.focus();
	await page.keyboard.press('Enter');
	const row = page.getByRole('region', { name: 'Zeile 8' });
	await expect(row).toBeVisible();
	await expect(entry).toHaveAttribute('aria-current', 'true');
	await checkPage(page);
	await expectNoOverflow(page, 'list and row');
	await row.getByRole('textbox', { name: 'Kilometerstand', exact: true }).fill('13000');
	await page.keyboard.press('Enter');
	await expect(page.getByText('Alle 12 Zeilen sind geklärt.')).toBeVisible();
	await button(page, 'Weiter').click();
	await expect(title(page, 'Stimmt das?')).toBeVisible();
	await expect(page.getByRole('row', { name: /^2025/ })).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'the summary');

	// One step back, and out of the page: that is asked.
	await page.goBack();
	await expect(title(page, 'Prüfen')).toBeVisible();
	await page
		.getByRole('navigation', { name: 'Hauptnavigation' })
		.getByRole('link', { name: 'Statistik', exact: true })
		.click();
	await page
		.getByRole('dialog', { name: 'Import verlassen?' })
		.getByRole('button', { name: 'Verlassen' })
		.click();
	await expect(title(page, 'Statistik')).toBeVisible();
	expect(await ask(page.context(), '/vehicles', undefined, 'GET')).toEqual([]);
});
