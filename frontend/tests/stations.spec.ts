import type { BrowserContext, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep, newPassword, newUsername } from './totp-flow.ts';

/**
 * The stations used before, picked instead of typed. The tests run in this order on one fresh database (./dev e2e
 * recreates it before this file runs). The stops that make the stations are created through the API, without an
 * odometer, so nothing here depends on their order; the form that logs a stop has its own test file.
 */

type Cookies = Awaited<ReturnType<BrowserContext['cookies']>>;
let session: Cookies = [];
let kombi = '';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const station = (page: Page, name = 'Tankstelle') => field(page, name);
const list = (page: Page, name = 'Häufig besuchte Tankstellen') =>
	page.getByRole('listbox', { name, exact: true });
const options = (page: Page) => list(page).getByRole('option');
/** The suggestion with this name; the spelling counts (the other stations of the same name differ in case). */
const named = (page: Page, name: RegExp) => options(page).filter({ hasText: name });
const save = (page: Page) => page.locator('.footer button[type=submit]');
const message = (page: Page) => page.locator('.messages');
const cell = (page: Page, label: string) =>
	page.getByRole('main').getByRole('listitem').filter({ hasText: label });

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

const stops = async (page: Page) =>
	(await call(page, 'GET', `/vehicles/${kombi}/fuel-stops`)).json.stops;

const HERE = { lat: '10.0001', lon: '20.0001' };
const THERE = { lat: '10.5', lon: '20.5' };

/** A stop in the past at a station (without or with its place); returns its ID. */
async function visit(page: Page, day: string, name: string, place?: { lat: string; lon: string }) {
	const made = await call(page, 'POST', `/vehicles/${kombi}/fuel-stops`, {
		occurred_at: `${day}T12:00:00+01:00`,
		odometer_km: null,
		volume_l: '40',
		price_entry: 'total',
		pump_total: '80.00',
		station_name: name,
		...(place ? { station_lat: place.lat, station_lon: place.lon } : {})
	});
	expect(made.status, JSON.stringify(made.json)).toBe(201);
	return made.json.id as string;
}

async function start(page: Page, path = '/add'): Promise<void> {
	if (session.length === 0) {
		// A failed test starts a new worker, which knows nothing of the first test: only then sign in again.
		await page.goto('/login');
		const login = { username: newUsername, password: newPassword };
		expect((await call(page, 'POST', '/auth/login', login)).status).toBe(200);
		session = await page.context().cookies();
		kombi = (await call(page, 'GET', '/vehicles')).json[0].id;
	}
	await page.context().addCookies(session);
	await page.goto(path);
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
}

/** The draft of the form as it is stored on the device. */
const draftValues = (page: Page) =>
	page.evaluate(() => {
		const key = Object.keys(localStorage).find((name) => name.includes('stop-draft'));
		return key ? JSON.parse(localStorage.getItem(key) ?? 'null').values : null;
	});

async function countTaps(page: Page): Promise<() => Promise<number>> {
	await page.evaluate(() => {
		const counter = window as unknown as { taps: number };
		counter.taps = 0;
		addEventListener('pointerdown', () => (counter.taps += 1), true);
		addEventListener(
			'keydown',
			(event) => {
				if (event.key === 'Enter') counter.taps += 1;
			},
			true
		);
	});
	return () => page.evaluate(() => (window as unknown as { taps: number }).taps);
}

async function fillRest(page: Page, litres: string, price: string, km: string) {
	await field(page, 'Liter').fill(litres);
	await field(page, 'Gesamtpreis').fill(price);
	await field(page, 'Kilometerstand').fill(km);
}

test('the most visited stations are one tap away, told apart by their last visit', async ({
	page
}) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, 'Überspringen').click();
	await expectHome(page);
	kombi = (
		await call(page, 'POST', '/vehicles', {
			name: 'Kombi',
			fuel_type: 'petrol',
			currency: 'CHF',
			tank_capacity_l: '50'
		})
	).json.id;
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: kombi })).status).toBe(200);
	session = await page.context().cookies();

	// Alpha Fuel three times in one place and once in another, spelled differently; Gamma Tank twice, Beta once.
	await visit(page, '2025-11-01', 'Alpha Fuel', HERE);
	await visit(page, '2025-11-05', 'Gamma Tank');
	await visit(page, '2025-11-08', 'alpha  fuel', HERE);
	await visit(page, '2025-11-12', 'Gamma Tank');
	await visit(page, '2025-11-15', 'ALPHA FUEL', HERE);
	await visit(page, '2025-11-20', 'Alpha Fuel', THERE);
	await visit(page, '2025-11-25', 'Beta Stop');
	// Deleted stops count for nothing.
	const gone = await visit(page, '2025-11-26', 'Delta Gone');
	await call(page, 'DELETE', `/vehicles/${kombi}/fuel-stops/${gone}`);

	await start(page);
	const taps = await countTaps(page);
	// Not folded away: the field is there without unfolding anything.
	await expect(page.locator('details')).not.toHaveAttribute('open', '');
	await expect(station(page)).toBeVisible();
	await station(page).click();
	await expect(list(page)).toBeVisible();
	await expect(station(page)).toHaveAttribute('aria-expanded', 'true');
	await expect(options(page)).toHaveCount(4);
	// Most visited first, then the most recent; the same name twice says when it was last visited.
	await expect(options(page).nth(0)).toContainText('ALPHA FUEL');
	await expect(options(page).nth(0)).toContainText('3-mal besucht, zuletzt am 15.11.2025');
	await expect(options(page).nth(1)).toContainText('Gamma Tank');
	await expect(options(page).nth(1)).toContainText('2-mal besucht, zuletzt am 12.11.2025');
	await expect(options(page).nth(2)).toContainText('Beta Stop');
	await expect(options(page).nth(2)).toContainText('Einmal besucht, am 25.11.2025');
	await expect(options(page).nth(3)).toContainText('Alpha Fuel');
	await expect(options(page).nth(3)).toContainText('Einmal besucht, am 20.11.2025');
	await expect(list(page).getByText('Delta Gone')).toHaveCount(0);
	await expect(page.getByRole('status').filter({ hasText: '4 Vorschläge' })).toBeAttached();
	for (const option of await options(page).all()) {
		const box = await option.boundingBox();
		expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
	}
	await checkPage(page);

	// One tap on the station takes over its name and its place; two taps in all.
	await named(page, /Alpha Fuel/).click();
	await expect(list(page)).toHaveCount(0);
	await expect(station(page)).toHaveValue('Alpha Fuel');
	await expect(station(page)).toBeFocused();
	await expect(page.getByText('Der Standort der Tankstelle wird mitgespeichert.')).toBeVisible();
	expect(await taps()).toBeLessThanOrEqual(2);
	await expect
		.poll(() => draftValues(page))
		.toMatchObject({ station_name: 'Alpha Fuel', station_lat: THERE.lat, station_lon: THERE.lon });

	await fillRest(page, '41', '76.26', '60015');
	await save(page).click();
	await expectHome(page);
	await expect(message(page).getByText(/76[.,]26 CHF/)).toBeVisible();
	expect((await stops(page))[0]).toMatchObject({
		station_name: 'Alpha Fuel',
		station_lat: THERE.lat,
		station_lon: THERE.lon
	});

	// The new stop counts: its station has two visits now and stands second.
	await page.goto('/add');
	await station(page).click();
	await expect(options(page)).toHaveCount(4);
	await expect(options(page).nth(1)).toContainText('Alpha Fuel');
	await expect(options(page).nth(1)).toContainText('2-mal besucht');
	await page.keyboard.press('Escape');
	await expect(list(page)).toHaveCount(0);
	await button(page, 'Abbrechen').click();
	await expectHome(page);
});

test('typing narrows the list; another name drops the place; the keyboard and Escape work', async ({
	page
}) => {
	await start(page);
	await station(page).click();
	await expect(options(page)).toHaveCount(4);

	// Typing narrows down, ignoring case and repeated spaces; "%" and "_" are ordinary characters.
	await station(page).pressSequentially('ALPHA  f');
	await expect(options(page)).toHaveCount(2);
	await station(page).fill('%');
	await expect(list(page)).toHaveCount(0);
	await expect(station(page)).toHaveAttribute('aria-expanded', 'false');
	await station(page).fill('bet');
	await expect(options(page)).toHaveCount(1);
	await expect(options(page).first()).toContainText('Beta Stop');

	// Arrow keys and Enter pick without leaving the field; Enter does not save the form.
	await station(page).fill('');
	await expect(options(page)).toHaveCount(4);
	for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown']) await station(page).press(key);
	const active = await station(page).getAttribute('aria-activedescendant');
	await expect(page.locator(`[id="${active}"]`)).toContainText('Gamma Tank');
	await station(page).press('Enter');
	await expect(station(page)).toHaveValue('Gamma Tank');
	await expect(list(page)).toHaveCount(0);
	await expect(page).toHaveURL(/\/add$/);
	// No place was saved for Gamma Tank.
	await expect
		.poll(() => draftValues(page))
		.toMatchObject({ station_name: 'Gamma Tank', station_lat: '' });

	// Escape closes the list and keeps what is typed; the field is still the one with the focus.
	await station(page).press('ArrowDown');
	await expect(list(page)).toBeVisible();
	await station(page).press('Escape');
	await expect(list(page)).toHaveCount(0);
	await expect(station(page)).toHaveValue('Gamma Tank');
	await expect(station(page)).toBeFocused();

	// A station with a place; spelled differently it is still that station.
	await station(page).fill('');
	await named(page, /ALPHA FUEL/).click();
	await expect(station(page)).toHaveValue('ALPHA FUEL');
	await expect
		.poll(() => draftValues(page))
		.toMatchObject({ station_lat: HERE.lat, station_lon: HERE.lon });
	await station(page).press('End');
	await station(page).pressSequentially(' ');
	await station(page).press('Escape');
	await station(page).fill('alpha fuel');
	await expect.poll(() => draftValues(page)).toMatchObject({ station_name: 'alpha fuel' });
	await expect.poll(() => draftValues(page)).toMatchObject({ station_lat: HERE.lat });
	// Another name does not keep the place of the station that was picked; neither does an empty field.
	await station(page).press('End');
	await station(page).pressSequentially('2');
	await expect(station(page)).toHaveValue('alpha fuel2');
	await expect.poll(() => draftValues(page)).toMatchObject({ station_lat: '', station_lon: '' });
	await station(page).fill('');
	await named(page, /ALPHA FUEL/).click();
	await expect.poll(() => draftValues(page)).toMatchObject({ station_lat: HERE.lat });
	await station(page).fill('');
	// Nothing left to keep: no draft.
	await expect.poll(() => draftValues(page)).toBeNull();

	// Tabbing on leaves the list behind.
	await station(page).focus();
	await expect(list(page)).toBeVisible();
	await page.keyboard.press('Tab');
	await expect(list(page)).toHaveCount(0);
	await button(page, 'Abbrechen').click();
	await expectHome(page);
});

test('a picked station survives a lost answer and a reload; an older draft has no place', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops$/);
	await start(page);
	const before = (await stops(page)).length;
	let lose: 'request' | 'answer' | null = 'answer';
	const sent: string[] = [];
	await page.route(/\/fuel-stops$/, async (route) => {
		if (route.request().method() !== 'POST') return route.continue();
		sent.push(route.request().postData() ?? '');
		if (lose === null) return route.continue();
		if (lose === 'answer') await route.fetch();
		return route.fulfill({ status: 502, contentType: 'text/html', body: '<h1>Bad gateway</h1>' });
	});
	await station(page).click();
	await named(page, /ALPHA FUEL/).click();
	await fillRest(page, '39', '72.20', '60215');
	await save(page).click();
	await expect(save(page)).toHaveText('Erneut versuchen');
	await expect.poll(async () => (await stops(page)).length).toBe(before + 1);

	// The draft keeps the station and its place; the reload brings them back.
	await page.reload();
	await expect(page.getByText(/^Nicht bestätigte Eingaben vom .+ sind wieder da/)).toBeVisible();
	await expect(station(page)).toHaveValue('ALPHA FUEL');
	await expect
		.poll(() => draftValues(page))
		.toMatchObject({ station_lat: HERE.lat, station_lon: HERE.lon });
	await checkPage(page);
	lose = null;
	await save(page).click();
	await expectHome(page);
	const all = await stops(page);
	expect(all).toHaveLength(before + 1);
	expect(all[0]).toMatchObject({ station_name: 'ALPHA FUEL', station_lat: HERE.lat });
	// The second try said exactly the same as the first one, so the server knew it again.
	await page.unroute(/\/fuel-stops$/);
	expect(sent).toHaveLength(2);
	expect(sent[1]).toBe(sent[0]);
	expect(JSON.parse(sent[0])).toMatchObject({ station_lat: HERE.lat, station_lon: HERE.lon });

	// A draft written by an older version of the app has a name and no place.
	await page.goto('/add');
	const me = (await call(page, 'GET', '/me')).json.id as string;
	await page.evaluate(
		([key]) =>
			localStorage.setItem(
				key,
				JSON.stringify({
					id: '0193e7a0-0000-7000-8000-0000000000aa',
					values: { volume_l: '12', station_name: 'Beta Stop' },
					sentAt: null,
					savedAt: '2026-12-01T10:00:00+01:00'
				})
			),
		[`gefuel.stop-draft.${me}.${kombi}`]
	);
	await page.reload();
	await expect(
		page.getByText(/^Nicht gespeicherte Eingaben vom .+ sind wieder da\./)
	).toBeVisible();
	await expect(station(page)).toHaveValue('Beta Stop');
	await expect(page.getByText('Der Standort der Tankstelle wird mitgespeichert.')).toHaveCount(0);
	await button(page, 'Abbrechen').click();
	await page.getByRole('dialog').getByRole('button', { name: 'Verwerfen', exact: true }).click();
	await expectHome(page);
});

test('without the list the field is a plain text field', async ({ page, guard }) => {
	guard.allowFailedLoad(/\/stations$/);
	await start(page);
	await page.route(/\/stations/, (route) => route.fulfill({ status: 500 }));
	await station(page).click();
	await station(page).pressSequentially('Eigene Tankstelle');
	await expect(list(page)).toHaveCount(0);
	await expect(station(page)).toHaveValue('Eigene Tankstelle');
	await expect(page.getByRole('alert')).toHaveCount(0);
	await fillRest(page, '10', '19.00', '60300');
	await save(page).click();
	await expectHome(page);
	expect((await stops(page))[0]).toMatchObject({
		station_name: 'Eigene Tankstelle',
		station_lat: null
	});
});

test('editing a stop: pick a station, its place goes along, another name drops it', async ({
	page
}) => {
	const id = await (async () => {
		await start(page, '/');
		return (await stops(page))[0].id as string;
	})();
	await page.goto(`/history/${id}`);
	await button(page, 'Bearbeiten').click();
	await expect(page.getByRole('heading', { level: 1, name: 'Tankstopp bearbeiten' })).toBeVisible();
	await expect(station(page)).toHaveValue('Eigene Tankstelle');
	await expect(cell(page, 'Koordinaten')).toContainText('Keine');

	await station(page).click();
	await expect(list(page)).toBeVisible();
	await named(page, /ALPHA FUEL/).click();
	await expect(cell(page, 'Koordinaten')).toContainText('10.0001 / 20.0001');
	await checkPage(page);
	// Another name than the picked station's: its place stays no longer.
	await station(page).press('End');
	await station(page).pressSequentially('x');
	await expect(cell(page, 'Koordinaten')).toContainText('Keine');
	await station(page).fill('');
	await named(page, /Beta Stop/).click();
	await expect(cell(page, 'Koordinaten')).toContainText('Keine');
	await station(page).fill('');
	await named(page, /ALPHA FUEL/).click();
	await expect(cell(page, 'Koordinaten')).toContainText('10.0001 / 20.0001');
	await save(page).click();
	await expect(
		page.getByRole('heading', { level: 1, name: 'Tankstopp', exact: true })
	).toBeVisible();
	await expect(message(page)).toContainText('Gespeichert');
	expect((await stops(page)).find((stop: { id: string }) => stop.id === id)).toMatchObject({
		station_name: 'ALPHA FUEL',
		station_lat: HERE.lat,
		station_lon: HERE.lon
	});

	// A place that is the stop's own (not a station's) stays while the name is corrected; emptying the name clears both.
	await button(page, 'Bearbeiten').click();
	await station(page).press('End');
	await station(page).pressSequentially('!');
	await expect(cell(page, 'Koordinaten')).toContainText('10.0001 / 20.0001');
	await station(page).fill('');
	await expect(cell(page, 'Koordinaten')).toContainText('Keine');
	await button(page, 'Abbrechen').click();
	await page.getByRole('dialog').getByRole('button', { name: 'Verwerfen', exact: true }).click();
});

test('small windows and very large text: the list is not covered and nothing overflows', async ({
	page
}) => {
	await start(page);
	for (const [width, height, size] of [
		[320, 568, '100%'],
		[390, 844, '200%'],
		[320, 568, '200%']
	] as const) {
		const what = `${width}x${height}, text ${size}`;
		await page.setViewportSize({ width, height });
		await page.goto('/add');
		await page.evaluate((text) => {
			document.documentElement.style.fontSize = text;
		}, size);
		await station(page).click();
		await expect.poll(() => options(page).count()).toBeGreaterThanOrEqual(4);
		// The field is in view below the top bar. The list stands above the footer when both fit between the two; in
		// a window too small for that, the field stays at the top and the list scrolls.
		const bar = await page.locator('.footer').boundingBox();
		const input = await station(page).boundingBox();
		const last = await options(page).last().boundingBox();
		if (!bar || !input || !last) throw new Error('not on the screen');
		expect(input.y, `${what}: the field stands under the top bar`).toBeGreaterThanOrEqual(44);
		const needs = last.y + last.height - input.y;
		if (needs <= bar.y - 44) {
			expect(last.y + last.height, `${what}: the list stands under the footer`).toBeLessThanOrEqual(
				bar.y + 1
			);
		}
		// The footer looks after the focused field too, sometimes only once the list is there (a slow first frame): it
		// must not push the field out at the top to make room for the list.
		await station(page).dispatchEvent('focusin');
		await page.evaluate(
			() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
		);
		expect(
			(await station(page).boundingBox())?.y ?? 0,
			`${what}: the footer pushed the field away`
		).toBeGreaterThanOrEqual(44);
		for (const option of await options(page).all()) {
			expect((await option.boundingBox())?.height ?? 0, what).toBeGreaterThanOrEqual(44);
		}
		await expectNoOverflow(page, what);
		await checkPage(page);
		await page.keyboard.press('Escape');
		await expect(save(page)).toBeAttached();
	}
});

test.describe('in English', { tag: '@one-size' }, () => {
	test.use({ locale: 'en-GB' });

	test('the texts', async ({ page }) => {
		await start(page);
		const english = field(page, 'Fuel station');
		await english.click();
		await expect(
			page.getByRole('listbox', { name: 'Most visited stations', exact: true })
		).toBeVisible();
		await expect(page.getByRole('option').first()).toContainText(/Visited \d+ times, last on/);
		await expect(page.getByRole('status').filter({ hasText: /\d suggestions?/ })).toBeAttached();
		await page.getByRole('option').first().click();
		await expect(page.getByText("The station's location is saved with the stop.")).toBeVisible();
		await page.getByRole('button', { name: 'Cancel', exact: true }).click();
		await page.getByRole('button', { name: 'Discard', exact: true }).click();
	});
});
