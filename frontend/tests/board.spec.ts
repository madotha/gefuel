import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	ask,
	expectHome,
	freshInstance,
	newPassword,
	newUsername,
	signedIn,
	useVehicle
} from './totp-flow.ts';

/**
 * The tiles each user chooses: the page to choose and order them with the keyboard, what is kept, what another vehicle shows, the switch
 * on a statistic, and an older server. The rules of the list and the numbers have unit tests (src/lib/dashboard/*.test.ts) and API
 * tests (tiles.rs); here is the way through the browser.
 */

const today = new Date('2026-03-20T12:00:00Z');

const stops = [
	['2025-02-01', 12400, 42],
	['2025-04-20', 13000, 36],
	['2025-07-10', 13600, 33],
	['2025-10-05', 14200, 36],
	['2026-01-10', 14800, 39],
	['2026-02-20', 15400, 36],
	['2026-03-10', 16100, 40]
] as const;

const main = (page: Page) => page.getByRole('main');
const me = async (page: Page) => ask(page.context(), '/me', undefined, 'GET');
/** What the account has stored: null is the standard. */
const stored = async (page: Page): Promise<string[] | null> => (await me(page)).board.tiles;

async function addVehicle(page: Page, name: string): Promise<string> {
	const made = await ask(page.context(), '/vehicles', {
		name,
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	return made.id;
}

const addStop = (
	page: Page,
	vehicle: string,
	[date, km, litres]: readonly [string, number, number]
) =>
	ask(page.context(), `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${date}T10:00:00Z`,
		odometer_km: String(km),
		volume_l: String(litres),
		price_entry: 'total',
		pump_total: '70.00'
	});

/** The names of the tiles of the overview in their order, from what the page shows. */
const shown = (page: Page) =>
	main(page)
		.locator('.tiles > *')
		.evaluateAll((all) =>
			all.map((element) => (element as HTMLElement).innerText.split('\n')[0].trim())
		);

const onTheOverview = (page: Page) => page.getByRole('region', { name: 'Auf der Übersicht' });
const more = (page: Page) => page.getByRole('region', { name: 'Weitere Kacheln' });
const status = (page: Page) => page.locator('[data-status]');

async function names(page: Page): Promise<string[]> {
	const rows = onTheOverview(page).getByRole('listitem');
	return rows.evaluateAll((all) =>
		all.map((row) => row.querySelector('.name')?.textContent?.trim() ?? '')
	);
}

test('choose the tiles, move them with the keyboard, keep them, and go back to the standard', async ({
	page
}) => {
	test.setTimeout(240_000);
	await page.clock.setFixedTime(today);
	await freshInstance(page);
	const kombi = await addVehicle(page, 'Kombi');
	for (const stop of stops) await addStop(page, kombi, stop);
	await ask(page.context(), `/vehicles/${kombi}/costs`, {
		category: 'service',
		amount: '240.00',
		occurred_at: '2026-01-15T10:00:00+01:00'
	});
	// With one vehicle there is no choice whose list it is.
	await page.goto('/settings/board');
	await expect(onTheOverview(page).getByRole('listitem').first()).toBeVisible();
	await expect(main(page).getByRole('switch')).toHaveCount(0);
	const roller = await addVehicle(page, 'Roller');
	await addStop(page, roller, ['2026-03-01', 3000, 5]);

	// Nobody who chose nothing sees a new board: the five tiles, and after them the two about all costs, because Kombi has a cost.
	await page.goto('/');
	await expectHome(page);
	await expect(main(page).getByRole('link', { name: /^Kosten 2026/ })).toBeVisible();
	const standard = isDesktop(page)
		? [
				'Ø Verbrauch',
				'Tanken / 100 km',
				'Seit dem Tanken',
				'Letzte 30 Tage',
				'Kosten 2026',
				'Kosten pro km'
			]
		: [
				'Ø Verbrauch',
				'Tanken / 100 km',
				'Seit dem Tanken',
				'Letzte 30 Tage',
				'Säulenpreis',
				'Kosten 2026',
				'Kosten pro km'
			];
	await expect.poll(() => shown(page)).toEqual(standard);
	await checkPage(page);

	// Roller has no cost: the two tiles are not there, and nothing says so.
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText('Seit dem Tanken')).toBeVisible();
	await expect(main(page).getByText('Kosten 2026')).toHaveCount(0);
	await useVehicle(page, 'Kombi');

	// The row at the end of the overview leads to the page.
	await main(page)
		.getByRole('link', { name: /^Übersicht anpassen/ })
		.click();
	await expect(page).toHaveURL(/\/settings\/board$/);
	await expect(page.getByRole('heading', { level: 1, name: 'Übersicht anpassen' })).toBeVisible();
	await expect(page.getByText('Du hast noch nichts geändert')).toBeVisible();
	expect(await names(page)).toEqual([
		'Ø Verbrauch',
		'Tanken / 100 km',
		'Seit dem Tanken',
		'Letzte 30 Tage',
		'Säulenpreis',
		'Kosten im Jahr',
		'Kosten pro km'
	]);
	await expect(more(page).getByRole('listitem')).toHaveCount(6);
	await expect(
		more(page).getByText('Was du dieses Jahr getankt hast, neben dem Jahr davor. Nur Tanken.')
	).toBeVisible();
	await checkPage(page);
	await expectNoOverflow(page, 'the page to choose');

	// The first change takes away what was removed, and nothing else: the other cost tile stays.
	await onTheOverview(page).getByRole('button', { name: 'Kosten pro km entfernen' }).click();
	const standardLeft = ['consumption', 'fuel_per_100', 'since_last', 'last_30_days', 'price'];
	await expect.poll(() => stored(page)).toEqual([...standardLeft, 'costs_year']);
	await onTheOverview(page).getByRole('button', { name: 'Kosten im Jahr entfernen' }).click();
	await expect.poll(() => stored(page)).toEqual(standardLeft);

	// Adding puts the tile at the end; the focus goes to its button in the list above, and a line says where it stands.
	await more(page).getByRole('button', { name: 'Kosten im Jahr hinzufügen' }).click();
	await expect(
		onTheOverview(page).getByRole('button', { name: 'Kosten im Jahr entfernen' })
	).toBeFocused();
	await expect(status(page)).toHaveText('Kosten im Jahr ist auf der Übersicht, Platz 6 von 6');
	await expect(page.getByText('Du hast noch nichts geändert')).toHaveCount(0);

	// Up with the keyboard: the focus stays on the same button, the line follows, and at the top that button is disabled, not gone.
	const up = onTheOverview(page).getByRole('button', { name: 'Kosten im Jahr nach oben' });
	const down = onTheOverview(page).getByRole('button', { name: 'Kosten im Jahr nach unten' });
	await up.focus();
	await page.keyboard.press('Enter');
	await expect(status(page)).toHaveText('Kosten im Jahr, Platz 5 von 6');
	await expect(up).toBeFocused();
	for (const place of [4, 3, 2, 1]) {
		await page.keyboard.press('Enter');
		await expect(status(page)).toHaveText(`Kosten im Jahr, Platz ${place} von 6`);
	}
	await expect(up).toBeDisabled();
	await expect(down).toBeFocused();
	await expect(up).toHaveCount(1);
	await page.keyboard.press('Space');
	await expect(status(page)).toHaveText('Kosten im Jahr, Platz 2 von 6');
	await expect(down).toBeFocused();

	// Quick taps one after the other lose nothing and keep their order.
	for (let tap = 0; tap < 3; tap += 1) await down.click();
	const afterTaps = [
		'consumption',
		'fuel_per_100',
		'since_last',
		'last_30_days',
		'costs_year',
		'price'
	];
	await expect.poll(() => stored(page)).toEqual(afterTaps);
	await expect(status(page)).toHaveText('Kosten im Jahr, Platz 5 von 6');

	// Remove: the tile is in the other list, with the focus on its button. Then another one is added.
	await onTheOverview(page).getByRole('button', { name: 'Letzte 30 Tage entfernen' }).click();
	await expect(more(page).getByRole('button', { name: 'Letzte 30 Tage hinzufügen' })).toBeFocused();
	await expect(status(page)).toHaveText('Letzte 30 Tage ist nicht mehr auf der Übersicht');
	await more(page).getByRole('button', { name: 'Tanken pro Monat hinzufügen' }).click();
	await expect(
		onTheOverview(page).getByRole('button', { name: 'Tanken pro Monat entfernen' })
	).toBeFocused();
	const chosen = ['consumption', 'fuel_per_100', 'since_last', 'costs_year', 'price', 'fuel_month'];
	await expect.poll(() => stored(page)).toEqual(chosen);
	await checkPage(page);

	// Kept after a reload, and the overview shows it: the wide tiles with their own look, the price in the green card on the desktop.
	await page.reload();
	await expect
		.poll(() => names(page))
		.toEqual([
			'Ø Verbrauch',
			'Tanken / 100 km',
			'Seit dem Tanken',
			'Kosten im Jahr',
			'Säulenpreis',
			'Tanken pro Monat'
		]);
	await page.goto('/');
	await expectHome(page);
	const grid = [
		'Ø Verbrauch',
		'Tanken / 100 km',
		'Seit dem Tanken',
		'Kosten 2026',
		'Säulenpreis',
		'Tanken pro Monat'
	];
	await expect
		.poll(() => shown(page))
		.toEqual(isDesktop(page) ? grid.filter((name) => name !== 'Säulenpreis') : grid);
	await expect(main(page).getByRole('link', { name: /^Tanken pro Monat/ })).toContainText(
		'pro Monat'
	);
	await checkPage(page);

	// Roller has no cost: that tile is left out there; the others stay, with a dash where a number is missing.
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText('Seit dem Tanken')).toBeVisible();
	await expect(main(page).getByText('Kosten 2026')).toHaveCount(0);
	await expect(main(page).getByText('Tanken pro Monat', { exact: true })).toBeVisible();
	await expect(main(page).getByText('braucht drei Monate')).toBeVisible();
	await useVehicle(page, 'Kombi');

	// Back to the standard: at once, and the stored choice is gone.
	await page.goto('/settings/board');
	await page.getByRole('button', { name: 'Zurück zum Standard' }).click();
	await expect(status(page)).toHaveText('Die Übersicht ist wieder der Standard.');
	await expect.poll(() => stored(page)).toBeNull();
	expect(await names(page)).toEqual([
		'Ø Verbrauch',
		'Tanken / 100 km',
		'Seit dem Tanken',
		'Letzte 30 Tage',
		'Säulenpreis',
		'Kosten im Jahr',
		'Kosten pro km'
	]);
	await expect(page.getByText('Du hast noch nichts geändert')).toBeVisible();
	await page.goto('/');
	await expect.poll(() => shown(page)).toEqual(standard);
});

test('the switch on a statistic puts its tiles on the overview and takes them off', async ({
	page
}) => {
	test.setTimeout(180_000);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);

	const four = ['consumption', 'fuel_per_100', 'since_last', 'last_30_days'];

	// One tile, one switch: on, because the standard has it.
	await page.goto('/stats/price');
	const price = main(page).getByRole('switch', { name: 'Auf der Übersicht zeigen' });
	await expect(price).toBeChecked();
	await checkPage(page);
	await price.click();
	await expect(price).not.toBeChecked();
	await expect.poll(() => stored(page)).toEqual([...four, 'costs_year', 'cost_per_km']);
	await price.click();
	await expect(price).toBeChecked();
	await expect.poll(() => stored(page)).toEqual([...four, 'costs_year', 'cost_per_km', 'price']);

	// Four tiles open the page of the fuel costs: one switch for each, with its name.
	await page.goto('/stats/fuel-costs');
	const group = main(page).getByRole('group', { name: 'Auf der Übersicht zeigen' });
	for (const [name, on] of [
		['Tanken / 100 km', true],
		['Letzte 30 Tage', true],
		['Tanken pro Monat', false],
		['Tanken im Jahresvergleich', false]
	] as const) {
		const choice = group.getByRole('switch', { name, exact: true });
		if (on) await expect(choice).toBeChecked();
		else await expect(choice).not.toBeChecked();
	}
	await checkPage(page);
	await group.getByRole('switch', { name: 'Tanken im Jahresvergleich' }).click();
	await expect.poll(async () => (await stored(page))?.at(-1)).toBe('year_compare');

	// The tile says in its words that it is fuel, and opens the page of this year.
	await page.goto('/');
	const compare = main(page).getByRole('link', { name: /^Tanken im Jahr 2026/ });
	await expect(compare).toBeVisible();
	await expect(compare).toContainText('bisher');
	await compare.click();
	await expect(page).toHaveURL(/\/stats\/fuel-costs\?year=2026$/);
	await expectNoOverflow(page, 'the fuel costs of the year');
});

test('a vehicle with a list of its own: from what is there, only for it, and back again', async ({
	page
}) => {
	test.setTimeout(240_000);
	await page.clock.setFixedTime(today);
	await signedIn(page, newUsername, newPassword);
	const common = ['since_last', 'price', 'per_tank'];
	await ask(page.context(), '/me/board', { tiles: common }, 'PATCH');
	const own = async (name: string): Promise<string[] | null> => {
		const all = (await ask(page.context(), '/vehicles', undefined, 'GET')) as {
			name: string;
			board: { tiles: string[] } | null;
		}[];
		return all.find((vehicle) => vehicle.name === name)?.board?.tiles ?? null;
	};
	await page.goto('/settings/board');
	const differs = main(page).getByRole('switch', { name: 'Eigene Auswahl für Kombi' });
	await expect(differs).not.toBeChecked();
	await expect(main(page).getByText('gilt für alle deine Fahrzeuge')).toBeVisible();

	// On: nothing on the overview changes, and from now on a change is only for Kombi.
	await differs.click();
	await expect(differs).toBeChecked();
	await expect.poll(() => own('Kombi')).toEqual(common);
	await expect(main(page).getByText('gilt nur für Kombi und nur für dich')).toBeVisible();
	await onTheOverview(page).getByRole('button', { name: 'Säulenpreis entfernen' }).click();
	await expect.poll(() => own('Kombi')).toEqual(['since_last', 'per_tank']);
	expect(await stored(page)).toEqual(common);
	await checkPage(page);
	await expectNoOverflow(page, 'the page to choose for one vehicle');

	// Each vehicle shows the list that counts for it.
	await page.goto('/');
	await expectHome(page);
	await expect.poll(() => shown(page)).toEqual(['Seit dem Tanken', 'Strecke pro Tank']);
	await expect(main(page).getByText('Säulenpreis')).toHaveCount(0);
	await useVehicle(page, 'Roller');
	await expect(main(page).getByText('Säulenpreis')).toBeVisible();

	// The switch on a statistic changes the list of the vehicle that is shown, and says when that is only for this one.
	await page.goto('/stats/price');
	const price = main(page).getByRole('switch', { name: 'Auf der Übersicht zeigen' });
	const only = main(page).getByText('Das gilt nur für Kombi');
	await expect(price).toBeChecked();
	await expect(only).toHaveCount(0);
	await useVehicle(page, 'Kombi');
	await expect(price).not.toBeChecked();
	await expect(only).toBeVisible();
	await checkPage(page);
	await price.click();
	await expect.poll(() => own('Kombi')).toEqual(['since_last', 'per_tank', 'price']);
	expect(await stored(page)).toEqual(common);

	// Beside another vehicle the page says who has its own.
	await useVehicle(page, 'Roller');
	await page.goto('/settings/board');
	await expect(main(page).getByText('Eine eigene Auswahl haben: Kombi.')).toBeVisible();
	await page.goto('/');
	await useVehicle(page, 'Kombi');

	// Off: the common list counts, the page says that the own one is gone, and can bring it back.
	await page.goto('/settings/board');
	await differs.click();
	await expect(main(page).getByText('Die eigene ist gelöscht.')).toBeVisible();
	await expect.poll(() => own('Kombi')).toBeNull();
	await expect
		.poll(() => names(page))
		.toEqual(['Seit dem Tanken', 'Säulenpreis', 'Strecke pro Tank']);
	await checkPage(page);
	await main(page).getByRole('button', { name: 'Eigene Auswahl zurückholen' }).click();
	await expect(differs).toBeChecked();
	await expect.poll(() => own('Kombi')).toEqual(['since_last', 'per_tank', 'price']);

	// The standard is put into the list of the vehicle, which stays its own.
	await page.getByRole('button', { name: 'Zurück zum Standard' }).click();
	await expect(status(page)).toContainText('Kombi behält eine eigene Auswahl.');
	await expect.poll(async () => (await own('Kombi'))?.length).toBe(7);
	await differs.click();
	await expect.poll(() => own('Kombi')).toBeNull();
	expect(await stored(page)).toEqual(common);
});

test.describe('a change the server refuses', () => {
	test.use({ serviceWorkers: 'block' });

	test('says so, shows what is saved, and the next change works', async ({ page, guard }) => {
		test.setTimeout(120_000);
		guard.allowFailedLoad(/\/me\/board$/);
		await page.clock.setFixedTime(today);
		await signedIn(page, newUsername, newPassword);
		await page.goto('/settings/board');
		await expect(onTheOverview(page).getByRole('listitem').first()).toBeVisible();
		const before = await names(page);
		await page.route(/\/me\/board$/, (route) => route.fulfill({ status: 500, body: '' }), {
			times: 1
		});
		const first = onTheOverview(page).getByRole('listitem').first();
		await first.getByRole('button', { name: /nach unten$/ }).click();
		await expect(page.getByText('Das hat nicht geklappt.')).toBeVisible();
		await expect.poll(() => names(page)).toEqual(before);
		await expect(status(page)).toHaveText('');
		await first.getByRole('button', { name: /nach unten$/ }).click();
		await expect(page.getByText('Das hat nicht geklappt.')).toHaveCount(0);
		await expect.poll(() => names(page)).toEqual([before[1], before[0], ...before.slice(2)]);
	});

	test('loses no choice of a vehicle, and is told when another vehicle is shown by then', async ({
		page,
		guard
	}) => {
		test.setTimeout(120_000);
		const its = /\/vehicles\/[\w-]+\/board$/;
		guard.allowFailedLoad(its);
		await page.clock.setFixedTime(today);
		await signedIn(page, newUsername, newPassword);
		await page.goto('/settings/board');
		const differs = main(page).getByRole('switch', { name: 'Eigene Auswahl für Kombi' });
		const saved = () => page.waitForResponse((response) => its.test(response.url()));
		await Promise.all([saved(), differs.click()]);
		const last = onTheOverview(page).getByRole('listitem').last();
		await Promise.all([saved(), last.getByRole('button', { name: /entfernen$/ }).click()]);
		const chosen = await names(page);
		await Promise.all([saved(), differs.click()]);

		// Taking it back fails: the page says so, and it can be tried again.
		const back = main(page).getByRole('button', { name: 'Eigene Auswahl zurückholen' });
		await page.route(its, (route) => route.fulfill({ status: 500, body: '' }), { times: 1 });
		await back.click();
		await expect(page.getByText('Das hat nicht geklappt.')).toBeVisible();
		await expect(differs).not.toBeChecked();
		await Promise.all([saved(), back.click()]);
		await expect(differs).toBeChecked();
		await expect.poll(() => names(page)).toEqual(chosen);

		// The answer comes when Roller is shown already.
		let answer = () => {};
		const held = new Promise<void>((resolve) => (answer = resolve));
		await page.route(
			its,
			async (route) => {
				await held;
				await route.fulfill({ status: 500, body: '' });
			},
			{ times: 1 }
		);
		await last.getByRole('button', { name: /entfernen$/ }).click();
		if (isDesktop(page)) await useVehicle(page, 'Roller');
		else {
			// The phone changes the vehicle on another page.
			await page.getByRole('button', { name: 'Zurück', exact: true }).click();
			await expect(page.getByRole('heading', { level: 1, name: 'Einstellungen' })).toBeVisible();
		}
		answer();
		await expect(
			page.getByText('Die letzte Änderung der Übersicht wurde nicht gespeichert.')
		).toBeVisible();

		// As the tests after this one know it: Kombi is shown, with the choice for all vehicles.
		if (isDesktop(page)) await useVehicle(page, 'Kombi');
		const kombi = (await me(page)).default_vehicle_id;
		await ask(page.context(), `/vehicles/${kombi}/board`, { tiles: null }, 'PATCH');
	});
});

test.describe('a server of an older release', () => {
	test.use({ serviceWorkers: 'block' });

	test('asks once more without tiles when it refuses them, and shows the five tiles of that time', async ({
		page,
		guard
	}) => {
		test.setTimeout(120_000);
		guard.allowFailedLoad(/\/summary$/);
		await page.clock.setFixedTime(today);
		const asked: string[] = [];
		await page.route(/\/api\/v1\/vehicles\/[\w-]+\/summary/, async (route) => {
			const url = new URL(route.request().url());
			asked.push(url.searchParams.has('tiles') ? 'with tiles' : 'without');
			if (!url.searchParams.has('tiles')) return route.continue();
			await route.fulfill({
				status: 422,
				contentType: 'application/problem+json',
				body: JSON.stringify({
					type: 'about:blank',
					title: 'Validation failed',
					status: 422,
					code: 'validation',
					errors: [{ field: 'today', code: 'invalid' }]
				})
			});
		});
		await signedIn(page, newUsername, newPassword);
		await expect(main(page).getByText('Seit dem Tanken')).toBeVisible();
		await expect(main(page).getByText('Ø Verbrauch')).toBeVisible();
		expect(asked.slice(0, 2)).toEqual(['with tiles', 'without']);
		await expect(main(page).getByText('braucht zwei Volltankungen')).toHaveCount(0);
	});

	test('has no board: nothing is asked with tiles, and nothing offers to choose them', async ({
		page
	}) => {
		test.setTimeout(120_000);
		await page.clock.setFixedTime(today);
		const asked: string[] = [];
		page.on('request', (request) => {
			if (/\/summary/.test(request.url())) asked.push(request.url());
		});
		await page.route(/\/api\/v1\/me$/, async (route) => {
			if (route.request().method() !== 'GET') return route.continue();
			const response = await route.fetch();
			const me = await response.json();
			delete me.board;
			await route.fulfill({ response, json: me });
		});
		await signedIn(page, newUsername, newPassword);
		await expect(main(page).getByText('Seit dem Tanken')).toBeVisible();
		await expect(main(page).getByText('Alle Auswertungen')).toBeVisible();
		await expect(main(page).getByText('Übersicht anpassen')).toHaveCount(0);
		expect(asked.length).toBeGreaterThan(0);
		expect(asked.filter((url) => url.includes('tiles='))).toEqual([]);
		await page.goto('/stats/price');
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		await expect(main(page).getByRole('switch')).toHaveCount(0);
		await page.goto('/settings/board');
		await expect(main(page).getByText('braucht der Server eine neuere Version')).toBeVisible();
		await expect(main(page).getByRole('button', { name: 'Zurück zum Standard' })).toHaveCount(0);
	});
});
