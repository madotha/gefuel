import type { BrowserContext, Locator, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import {
	expectHome,
	expectVehicle,
	firstRunToTotpStep,
	newPassword,
	signIn,
	signOut,
	useVehicle
} from './totp-flow.ts';
import { newUsername } from './flow.ts';

/**
 * Logging a fuel stop. The tests run in this order on one fresh database (./dev e2e recreates it before this file runs);
 * each one logs its stops a day or more after those of the test before, so the odometer keeps rising. The session of the
 * first test is used again: signing in is limited to a few requests per minute. On the desktop the form is a sheet over the
 * dashboard; the keyboard there and other pages behind it are tested in history-table.spec.ts.
 */

type Cookies = Awaited<ReturnType<BrowserContext['cookies']>>;
let session: Cookies = [];
let kombi = '';
let moped = '';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
/** A field by its label; the choice of the price has segments with the same names. */
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const toggle = (page: Page, name: string) =>
	page.getByRole('switch', { name, exact: true }).click();
const entry = (page: Page, name: string) =>
	page.getByRole('radio', { name, exact: true }).check({ force: true });
const more = (page: Page) => page.locator('summary').click();
const footer = (page: Page) => page.locator('.footer .values');
const message = (page: Page) => page.locator('.messages');
const save = (page: Page) => page.locator('.footer button[type=submit]');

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

const stops = async (page: Page, vehicle = kombi) =>
	(await call(page, 'GET', `/vehicles/${vehicle}/fuel-stops`)).json.stops;

/** `YYYY-MM-DDTHH:mm`, days before now, in the browser's time zone. */
const daysAgo = (page: Page, days: number) =>
	page.evaluate((back) => {
		const at = new Date(Date.now() - back * 86_400_000);
		const two = (n: number) => String(n).padStart(2, '0');
		return `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}T${two(at.getHours())}:${two(at.getMinutes())}`;
	}, days);

async function start(page: Page, path = '/'): Promise<void> {
	if (session.length === 0) {
		// A failed test starts a new worker, which knows nothing of the first test: only then sign in again.
		await page.goto('/login');
		const login = { username: newUsername, password: newPassword };
		expect((await call(page, 'POST', '/auth/login', login)).status).toBe(200);
		session = await page.context().cookies();
		for (const vehicle of (await call(page, 'GET', '/vehicles')).json) {
			if (vehicle.name === 'Kombi') kombi = vehicle.id;
			else moped = vehicle.id;
		}
	}
	await page.context().addCookies(session);
	await page.goto(path);
	// Leaving while the page still loads its files would be reported as an error.
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
}

async function openForm(page: Page): Promise<void> {
	await page.goto('/add');
	await expect(field(page, 'Liter')).toBeVisible();
}

async function fill(page: Page, litres: string, price: string, km: string, days: number) {
	await field(page, 'Liter').fill(litres);
	await field(page, 'Bezahlter Preis').fill(price);
	await field(page, 'Kilometerstand').fill(km);
	await field(page, 'Datum und Uhrzeit').fill(await daysAgo(page, days));
}

async function expectSaved(page: Page, text: string | RegExp): Promise<void> {
	await expectHome(page);
	await expect(message(page).getByText(text)).toBeVisible();
}

/** Counts every tap and every Enter key from now on: what the hand does besides typing. */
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

/** From the dashboard to the saved stop, as at the pump. */
async function atThePump(
	page: Page,
	words: { add: string; litres: string; price: string; km: string; save: string },
	typed: { litres: string; price: string; km: string }
): Promise<number> {
	const taps = await countTaps(page);
	await page.getByRole('navigation').getByRole('link', { name: words.add, exact: true }).click();
	const focused = async (name: string) => expect(field(page, name)).toBeFocused();
	await focused(words.litres);
	// On the desktop Enter saves, and Tab leads on.
	const next = isDesktop(page) ? 'Tab' : 'Enter';
	await page.keyboard.type(typed.litres);
	await page.keyboard.press(next);
	await focused(words.price);
	await page.keyboard.type(typed.price);
	await page.keyboard.press(next);
	await focused(words.km);
	await page.keyboard.type(typed.km);
	await button(page, words.save).click();
	return taps();
}

test('at the pump: at most four taps besides typing', async ({ page }) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, 'Überspringen').click();
	await expectHome(page);
	const add = async (name: string, more = {}) =>
		(
			await call(page, 'POST', '/vehicles', {
				name,
				fuel_type: 'petrol',
				currency: 'CHF',
				...more
			})
		).json.id;
	kombi = await add('Kombi', { tank_capacity_l: '50' });
	moped = await add('Moped');
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: kombi })).status).toBe(200);
	session = await page.context().cookies();
	await page.goto('/');

	const words = {
		add: 'Tankstopp erfassen',
		litres: 'Liter',
		price: 'Bezahlter Preis',
		km: 'Kilometerstand',
		save: 'Speichern'
	};
	const count = await atThePump(page, words, { litres: '40,2', price: '74.10', km: '48215' });
	test.info().annotations.push({ type: 'taps', description: String(count) });
	expect(count).toBeLessThanOrEqual(4);
	await expectSaved(page, /^Gespeichert: 74[.,]10 CHF\. Den Verbrauch siehst du ab der nächsten/);
	await checkPage(page);

	const [stop] = await stops(page);
	expect(stop).toMatchObject({
		volume_l: '40.2',
		pump_total: '74.10',
		pump_price_per_l: '1.843',
		odometer_km: '48215',
		is_full: true
	});
	// The time of the phone with its offset, not a time in UTC.
	const offset = await page.evaluate(() => 0 - new Date().getTimezoneOffset());
	const sent = stop.occurred_at as string;
	const sentOffset = sent.endsWith('Z')
		? 0
		: Number(`${sent.at(-6)}1`) * (Number(sent.slice(-5, -3)) * 60 + Number(sent.slice(-2)));
	expect(sentOffset).toBe(offset);
	expect(Math.abs(Date.now() - Date.parse(sent))).toBeLessThan(5 * 60_000);
	// Make room for the later tests: this one was three weeks ago.
	const { status } = await call(page, 'PUT', `/vehicles/${kombi}/fuel-stops/${stop.id}`, {
		version: stop.version,
		occurred_at: new Date(Date.now() - 21 * 86_400_000).toISOString(),
		odometer_km: '48215',
		is_full: true,
		missed_previous: false,
		volume_l: '40.2',
		price_entry: 'total',
		pump_total: '74.10',
		paid_entry: 'calculated',
		currency: 'CHF'
	});
	expect(status).toBe(200);
});

test('values are calculated live; per litre, coupon and the message with the consumption', async ({
	page
}) => {
	await start(page, '/add');
	await expect(footer(page)).toContainText('Preis pro Liter');
	await expect(footer(page)).toContainText('–');
	// The last reading comes from the server, and the difference follows the typing.
	await expect(page.getByText(/^Zuletzt: 48\D?215 km$/)).toBeVisible();
	await field(page, 'Kilometerstand').fill('48815');
	await expect(page.getByText('+600 km seit dem letzten Stopp', { exact: true })).toBeVisible();

	// Letters and a decimal too many never get into the field; comma and point both work.
	await field(page, 'Liter').click();
	await page.keyboard.type('4x2,2005');
	await expect(field(page, 'Liter')).toHaveValue('42,200');
	await field(page, 'Bezahlter Preis').fill('78.45');
	await expect(footer(page)).toContainText(/1[.,]859 CHF\/L/);
	await expect(footer(page)).toContainText(/Bezahlt\s*78[.,]45 CHF/);

	await entry(page, 'Preis pro Liter');
	await field(page, 'Preis pro Liter').fill('1,859');
	await expect(footer(page)).toContainText(/Preis an der Säule\s*78[.,]45 CHF/);
	await toggle(page, 'Rabatt (Coupon)');
	await expect(field(page, 'Rabatt pro Liter')).toHaveValue(/^0[.,]05$/);
	await expect(footer(page)).toContainText(/Bezahlt\s*76[.,]34 CHF/);
	await field(page, 'Datum und Uhrzeit').fill(await daysAgo(page, 18));
	await checkPage(page);

	await save(page).click();
	await expectSaved(page, /^Gespeichert: 76[.,]34 CHF\. 7[.,]0 L\/100\skm seit der letzten/);
	expect((await stops(page))[0]).toMatchObject({
		price_entry: 'unit',
		pump_price_per_l: '1.859',
		pump_total: '78.45',
		coupon_per_l: '0.05',
		paid_total: '76.34'
	});

	// The message stays while the pointer is on it, does not cover the add button and can be closed.
	const box = async (what: Locator) => {
		const found = await what.boundingBox();
		if (!found) throw new Error('not on the screen');
		return found;
	};
	const shown = await box(message(page).locator('.toast'));
	const plus = await box(
		page.getByRole('navigation').getByRole('link', { name: 'Tankstopp erfassen' })
	);
	const apart =
		shown.y + shown.height <= plus.y ||
		shown.x >= plus.x + plus.width ||
		shown.x + shown.width <= plus.x;
	expect(apart).toBe(true);
	await message(page).getByRole('button', { name: 'Schließen' }).focus();
	await page.waitForTimeout(6500);
	await expect(message(page).locator('.toast')).toBeVisible();
	await message(page).getByRole('button', { name: 'Schließen' }).click();
	await expect(message(page).locator('.toast')).toHaveCount(0);

	// The next coupon starts with this one.
	await openForm(page);
	await field(page, 'Liter').fill('10');
	await toggle(page, 'Rabatt (Coupon)');
	await field(page, 'Rabatt pro Liter').fill('0.07');
	await button(page, 'Abbrechen').click();
	await button(page, 'Verwerfen').click();
	await expectHome(page);
});

test('partial fill, unknown odometer, foreign currency and the optional details', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops$/);
	await start(page, '/add');
	await fill(page, '20', '37.20', '49015', 16);
	await toggle(page, 'Voll getankt');
	await save(page).click();
	await expectSaved(page, /Teilfüllung: Den Verbrauch siehst du nach der nächsten Volltankung/);

	await openForm(page);
	await field(page, 'Liter').fill('15');
	await field(page, 'Datum und Uhrzeit').fill(await daysAgo(page, 15));
	await more(page);
	await toggle(page, 'Kilometerstand unbekannt');
	await expect(field(page, 'Kilometerstand')).toHaveCount(0);
	await field(page, 'Währung').fill('eur');
	await field(page, 'Bezahlter Preis').fill('30.00');
	await expect(footer(page)).toContainText(/2[.,]000 EUR\/L/);
	await field(page, 'Tankstelle').fill('Hauptstrasse');
	await field(page, 'Tags').fill('Ferien, Winter');
	await field(page, 'Notiz').fill('Zeile 1\nZeile 2');
	await page
		.getByRole('combobox', { name: 'Treibstoff', exact: true })
		.selectOption({ label: 'Anderer Treibstoff' });
	await field(page, 'Welcher Treibstoff? (optional)').fill('E85');
	// The list of the stations closes a moment after its field is left; on the desktop it lies over a switch until then.
	await expect(page.locator('.station .panel')).toHaveCount(0);
	await checkPage(page);

	// Which rate counts: these tests run with FX_PROVIDER=none (never a request to the ECB), so the answer with a rate
	// is made up here. What the server answers is tested in backend/crates/gefuel/tests/exchange_rates.rs.
	const currency = field(page, 'Währung');
	const rates = '**/api/v1/exchange-rates?*';
	await expect(page.getByText(/^Bitte gib den Kurs ein/)).toBeVisible();
	await page.route(rates, (route) =>
		route.fulfill({ json: { rate: '0.9412', rate_date: '2026-03-13', reason: null } })
	);
	await currency.fill('chf');
	await currency.fill('eur');
	await expect(page.getByText(/gilt der Kurs der EZB vom .*2026: 0[.,]9412\.$/)).toBeVisible();
	await expect(page.getByText(/^Bezahlt: 28[.,]24 CHF$/)).toBeVisible();
	await page.unroute(rates);
	await currency.fill('chf');
	await currency.fill('eur');
	await expect(page.getByText(/^Bitte gib den Kurs ein/)).toBeVisible();

	// Without a rate the server says so: at the field, which gets the focus.
	await page.locator('summary').click();
	await save(page).click();
	const rate = field(page, 'Kurs: 1 EUR in CHF');
	await expect(rate).toBeFocused();
	await expect(page.getByText(/keinen automatischen Kurs/)).toBeVisible();
	await rate.fill('0,94');
	await expect(page.getByText(/keinen automatischen Kurs/)).toHaveCount(0);
	await expect(page.getByText(/^Bezahlt: 28[.,]20 CHF$/)).toBeVisible();
	await save(page).click();
	await expectSaved(page, /30[.,]00 EUR\. Ohne Kilometerstand gibt es/);
	expect((await stops(page))[0]).toMatchObject({
		odometer_km: null,
		currency: 'EUR',
		fx_rate: '0.94',
		fx_source: 'manual',
		paid_total_vehicle: '28.20',
		fuel_type: 'other',
		fuel_type_other: 'E85',
		station_name: 'Hauptstrasse',
		tags: ['Ferien', 'Winter'],
		note: 'Zeile 1\nZeile 2'
	});
});

test('unusual values ask once, wrong ones say why', async ({ page }) => {
	await start(page, '/add');
	const before = (await stops(page)).length;
	await fill(page, '55', '102.30', '49415', 12);
	await save(page).click();
	const warning = page.getByText(/^55 L sind mehr, als in den Tank passen \(50 L\)/);
	await expect(warning).toBeVisible();
	await expect(save(page)).toHaveText('Trotzdem speichern');
	expect(await stops(page)).toHaveLength(before);
	await checkPage(page);

	// Another warning asks again; without one the button is back to normal.
	await field(page, 'Liter').fill('56');
	await field(page, 'Liter').blur();
	await expect(save(page)).toHaveText('Speichern');
	await field(page, 'Liter').fill('45');
	await field(page, 'Bezahlter Preis').fill('83.70');
	await field(page, 'Bezahlter Preis').blur();
	await expect(page.locator('.warning')).toHaveCount(0);
	await field(page, 'Liter').fill('55');
	await field(page, 'Bezahlter Preis').fill('102.30');
	await field(page, 'Bezahlter Preis').blur();
	await expect(warning).toBeVisible();
	// The very same question was asked before.
	await expect(save(page)).toHaveText('Trotzdem speichern');
	await save(page).click();
	await expectSaved(page, /Gespeichert: 102[.,]30 CHF/);
	expect(await stops(page)).toHaveLength(before + 1);

	// An empty form: every missing field says so, the first one has the focus.
	await openForm(page);
	await save(page).click();
	await expect(page.getByText('Bitte ausfüllen.', { exact: true })).toHaveCount(3);
	await expect(field(page, 'Liter')).toBeFocused();
	await field(page, 'Liter').fill('1');
	await expect(page.getByText('Bitte ausfüllen.', { exact: true })).toHaveCount(2);
});

test('a stop that was not logged: one question in the form, and a quiet line on the page of the stop', async ({
	page
}) => {
	await start(page);
	const body = { name: 'Oldtimer', fuel_type: 'petrol', currency: 'CHF' };
	const vehicle = (await call(page, 'POST', '/vehicles', body)).json.id;
	const log = async (days: number, km: number, litres: string) => {
		const { status } = await call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
			occurred_at: new Date(Date.now() - days * 86_400_000).toISOString(),
			odometer_km: String(km),
			volume_l: litres,
			price_entry: 'total',
			pump_total: '80.00'
		});
		expect(status).toBe(201);
	};
	// 7.0 L/100 km, five times. Then 1600 km with one tank.
	for (let n = 0; n <= 5; n += 1) await log(70 - n * 10, 10_000 + n * 600, '42');
	await page.reload();
	await useVehicle(page, 'Oldtimer');
	await openForm(page);
	await fill(page, '44', '80', '14600', 1);
	await field(page, 'Kilometerstand').blur();
	const question = page.getByText(
		/^Das ergibt nur 2[.,]8 statt .* 7[.,]0 L\/100 km\.\s+Fehlt ein Tankstopp\?$/
	);
	const yes = button(page, 'Ja, davor fehlt ein Tankstopp');
	await expect(question).toBeVisible();
	await expect(page.locator('.warning')).toHaveCount(1);
	await expect(page.getByText(/ungewöhnlich viel/)).toHaveCount(0);
	await checkPage(page);

	await yes.click();
	await expect(page.getByText(/^Vermerkt: Davor fehlt ein Tankstopp/)).toBeVisible();
	await expect(page.locator('.warning')).toHaveCount(0);
	await button(page, 'Rückgängig').click();
	await expect(question).toBeVisible();

	// As far as this it is asked once more before saving, like before.
	await save(page).click();
	await expect(save(page)).toHaveText('Trotzdem speichern');
	await save(page).click();
	await expectSaved(page, /^Gespeichert/);

	const [stored] = await stops(page, vehicle);
	await page.goto(`/history/${stored.id}`);
	await expect(question).toBeVisible();
	await yes.click();
	await expect(question).toHaveCount(0);
	await expect(page.getByText('Nicht erfasst', { exact: true })).toBeVisible();
	expect((await stops(page, vehicle))[0].missed_previous).toBe(true);
	await message(page).getByRole('button', { name: 'Rückgängig', exact: true }).click();
	await expect(question).toBeVisible();
	expect((await stops(page, vehicle))[0].missed_previous).toBe(false);
	await checkPage(page);
	await page.goto('/');
	await useVehicle(page, 'Kombi');
});

test('an odometer that does not fit names the stops next to it', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops$/);
	await start(page, '/add');
	await fill(page, '30', '55.80', '50000', 17);
	await save(page).click();
	const error = page.getByText(/^Muss zwischen 48\D?815 km \(.+\) und 49\D?015 km \(.+\) liegen/);
	await expect(error).toBeVisible();
	await expect(field(page, 'Kilometerstand')).toBeFocused();
	await checkPage(page);

	await field(page, 'Datum und Uhrzeit').fill(await daysAgo(page, 10));
	await field(page, 'Kilometerstand').fill('49000');
	await expect(page.getByText(/^415 km weniger als beim letzten Stopp$/)).toBeVisible();
	await save(page).click();
	await expect(page.getByText(/^Muss mindestens 49\D?415 km sein: So viel stand am/)).toBeVisible();
	await button(page, 'Abbrechen').click();
	await button(page, 'Verwerfen').click();
	await expectHome(page);
});

// With storage the stop waits in the outbox instead (offline.spec.ts and src/lib/offline/sync.test.ts).
test('a lost answer on a device without IndexedDB, then trying again: exactly one stop', async ({
	page,
	guard
}) => {
	await page.addInitScript(() => Object.defineProperty(window, 'indexedDB', { value: undefined }));
	guard.allowFailedLoad(/^\/api\/v1\/vehicles\/[\w-]+\/fuel-stops(\/[\w-]+)?$/);
	await start(page, '/add');
	const before = (await stops(page)).length;
	let lose: 'request' | 'answer' | null = 'request';
	await page.route(/\/fuel-stops$/, async (route) => {
		if (route.request().method() !== 'POST' || lose === null) return route.continue();
		if (lose === 'answer') await route.fetch();
		return route.fulfill({ status: 502, contentType: 'text/html', body: '<h1>Bad gateway</h1>' });
	});
	await fill(page, '41', '76.26', '50015', 9);
	await save(page).click();
	const kept = page.getByText(/bleiben auf diesem Gerät erhalten.*nicht doppelt gespeichert/);
	await expect(kept).toBeVisible();
	await expect(save(page)).toHaveText('Erneut versuchen');
	await checkPage(page);

	// The answer gets lost, the stop does not. Then even the page is loaded again.
	lose = 'answer';
	await save(page).click();
	await expect(save(page)).toHaveText('Erneut versuchen');
	await expect.poll(async () => (await stops(page)).length).toBe(before + 1);
	await page.reload();
	await expect(page.getByText(/^Nicht bestätigte Eingaben vom .+ sind wieder da/)).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('41');
	await checkPage(page);
	lose = null;
	await save(page).click();
	await expectSaved(page, /76[.,]26 CHF/);
	expect(await stops(page)).toHaveLength(before + 1);

	// The same again, but changed before the second try: the app asks which values count.
	await openForm(page);
	lose = 'answer';
	await fill(page, '40', '74.40', '50615', 6);
	await save(page).click();
	await expect(save(page)).toHaveText('Erneut versuchen');
	lose = null;
	await field(page, 'Liter').fill('42');
	await save(page).click();
	await expect(page.getByText(/^Gespeichert sind 40 L für 74[.,]40 CHF am/)).toBeVisible();
	await checkPage(page);
	await button(page, 'Meine Eingaben speichern').click();
	await expectSaved(page, /74[.,]40 CHF/);
	const all = await stops(page);
	expect(all).toHaveLength(before + 2);
	expect(all[0].volume_l).toBe('42');
});

test('the draft: after a reload, for another vehicle, discarded, and gone after signing out', async ({
	page
}) => {
	await start(page, '/add');
	await expectVehicle(page, 'Kombi');
	await field(page, 'Liter').fill('33,3');
	await field(page, 'Bezahlter Preis').fill('60');
	await page.reload();
	await expect(
		page.getByText(/^Nicht gespeicherte Eingaben vom .+ sind wieder da\.$/)
	).toBeVisible();
	await expect(field(page, 'Liter')).toHaveValue('33,3');

	// The wrong vehicle: what is typed moves along.
	await useVehicle(page, 'Moped');
	await expect(field(page, 'Liter')).toHaveValue('33,3');
	const keys = () =>
		page.evaluate(() => Object.keys(localStorage).filter((key) => key.includes('stop-draft')));
	await expect.poll(keys).toHaveLength(1);
	expect((await keys())[0]).toContain(moped);

	// The back gesture leaves and keeps the draft; "Cancel" asks.
	await page.goto('/');
	await page.getByRole('navigation').getByRole('link', { name: 'Tankstopp erfassen' }).click();
	await expect(field(page, 'Liter')).toHaveValue('33,3');
	await page.goBack();
	await expectHome(page);
	await page.goForward();
	await expect(field(page, 'Liter')).toHaveValue('33,3');
	await button(page, 'Abbrechen').click();
	await expect(page.getByRole('heading', { name: 'Eingaben verwerfen?' })).toBeVisible();
	await checkPage(page);
	await button(page, 'Weiter bearbeiten').click();
	await expect(page.getByRole('heading', { name: 'Eingaben verwerfen?' })).toBeHidden();
	await expect(field(page, 'Liter')).toHaveValue('33,3');
	await button(page, 'Verwerfen').click();
	await expect(field(page, 'Liter')).toHaveValue('');
	await expect.poll(keys).toHaveLength(0);
	// Nothing typed: nothing to ask.
	await button(page, 'Abbrechen').click();
	await expectHome(page);

	await page.getByRole('navigation').getByRole('link', { name: 'Tankstopp erfassen' }).click();
	await field(page, 'Liter').fill('12');
	await expect.poll(keys).toHaveLength(1);
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: kombi })).status).toBe(200);
	await page.goto('/');
	await signOut(page);
	expect(await keys()).toEqual([]);
	await signIn(page, newUsername, newPassword);
	session = await page.context().cookies();
});

test('the keyboard, small windows and very large text', async ({ page, browserName }) => {
	await start(page, '/add');
	for (const [width, height, size] of [
		[320, 568, '100%'],
		[375, 667, '100%'],
		[390, 844, '200%'],
		[320, 568, '200%']
	] as const) {
		const what = `${width}x${height}, text ${size}`;
		await page.setViewportSize({ width, height });
		await openForm(page);
		await page.evaluate((text) => {
			document.documentElement.style.fontSize = text;
		}, size);
		await fill(page, '42.2', '78.45', '50700', 1);
		if (!(await page.locator('details').evaluate((d: HTMLDetailsElement) => d.open)))
			await more(page);
		await expectNoOverflow(page, what);
		await checkPage(page);
		// Which vehicle it is stays in view, also at the end of the page.
		await field(page, 'Notiz').scrollIntoViewIfNeeded();
		const pill = button(page, 'Kombi: Fahrzeug wechseln');
		await expect(pill).toBeInViewport({ ratio: 1 });
		const cut = await pill.locator('span').evaluate((name) => name.scrollWidth - name.clientWidth);
		// Firefox sets this name a little wider: at the most extreme size its last letter gives way to the dots.
		expect(cut, `the vehicle's name at ${what}`).toBeLessThanOrEqual(
			browserName === 'firefox' ? 4 : 1
		);
		// With very large text on the smallest phone the footer stands at the end of the form.
		if (width === 320 && size === '200%') await save(page).scrollIntoViewIfNeeded();
		await expect(save(page)).toBeInViewport({ ratio: 1 });
		await button(page, 'Abbrechen').click();
		await button(page, 'Verwerfen').click();
		await expectHome(page);
	}

	// No browser under test has an on-screen keyboard: the visible part of the window is made smaller by hand.
	await page.setViewportSize({ width: 375, height: 667 });
	await openForm(page);
	await page.evaluate(() => {
		const visual = window.visualViewport as VisualViewport;
		Object.defineProperty(visual, 'height', { configurable: true, get: () => 367 });
		visual.dispatchEvent(new Event('resize'));
	});
	for (const name of ['Liter', 'Bezahlter Preis', 'Kilometerstand']) {
		await field(page, name).focus();
		await expect
			.poll(async () => {
				const input = await field(page, name).boundingBox();
				const bar = await page.locator('.footer').boundingBox();
				const action = await save(page).boundingBox();
				if (!input || !bar || !action) return 'missing';
				if (action.y + action.height > 367) return 'save button under the keyboard';
				if (input.y + input.height > bar.y) return `${name} under the footer`;
				return input.y < 44 ? `${name} under the top bar` : 'visible';
			})
			.toBe('visible');
	}
});

test.describe('in English', { tag: '@one-size' }, () => {
	test.use({ locale: 'en-GB' });

	test('at the pump: at most four taps besides typing', async ({ page }) => {
		await start(page);
		await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
		const words = {
			add: 'Log a fuel stop',
			litres: 'Litres',
			price: 'Price paid',
			km: 'Odometer',
			save: 'Save'
		};
		const count = await atThePump(page, words, { litres: '42.2', price: '78,45', km: '51215' });
		test.info().annotations.push({ type: 'taps', description: String(count) });
		expect(count).toBeLessThanOrEqual(4);
		await expect(
			message(page).getByText(/^Saved: 78\.45 CHF\. 7\.0 L\/100\skm since the last full tank\.$/)
		).toBeVisible();
		await expect(page).toHaveURL(/\/$/);
		await checkPage(page);
	});
});
