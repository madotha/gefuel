import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { swipe } from './finger.ts';
import {
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	skipVehicle,
	useVehicle
} from './totp-flow.ts';

/**
 * The dashboard with stops made through the app's own API. The browser's date is fixed, so every number and text is
 * known. The tests run in this order on one fresh database (./dev e2e recreates it before this file runs).
 */

const today = new Date('2026-03-20T12:00:00Z');
const summaryPath = /^\/api\/v1\/vehicles\/[\w-]+\/summary$/;
const summaryRoute = (url: URL) => summaryPath.test(url.pathname);

async function post(page: Page, path: string, body: unknown): Promise<{ id: string }> {
	const answer = await page.evaluate(
		async ([url, json]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(json)
			});
			return { status: response.status, json: await response.json() };
		},
		[path, body] as const
	);
	expect(answer.status, JSON.stringify(answer.json)).toBe(201);
	return answer.json;
}

const addVehicle = async (page: Page, name: string, currency: string) =>
	(await post(page, '/vehicles', { name, fuel_type: 'petrol', currency })).id;

/** Litres for a total at the pump, on a date, at an odometer. */
const addStop = async (
	page: Page,
	vehicle: string,
	[date, km, litres, total]: [string, string | null, string, string],
	more: Record<string, unknown> = {}
) =>
	(
		await post(page, `/vehicles/${vehicle}/fuel-stops`, {
			occurred_at: `${date}T10:00:00Z`,
			odometer_km: km,
			volume_l: litres,
			price_entry: 'total',
			pump_total: total,
			...more
		})
	).id;

const foreground = (page: Page) =>
	page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
const hero = (page: Page) =>
	page.getByRole('link', { name: /^(Letzter Tankstopp|Last fuel stop)/ });
/** The one of the consumption is a link to its history as soon as it has a number. */
const tile = (page: Page, name: string) =>
	page
		.getByRole('group', { name, exact: true })
		.or(page.getByRole('main').locator('a.tile').filter({ hasText: name }));
/** What is on screen, without line breaks and the texts for screen readers. */
const seen = async (page: Page, name: string) =>
	(await tile(page, name).innerText()).replace(/\s+/g, ' ');
const average = 'Durchschnittlicher Verbrauch';
const cost = 'Durchschnittliche Kosten für Tanken pro 100 km';
const month = 'Kosten der letzten 30 Tage';
const line = (page: Page) => page.getByRole('img', { name: /^(Preis pro Liter|Price per litre)/ });

/** One point of the line after the other, by finger or mouse and by keyboard. Three stops: 28 Feb, 3 and 11 March. */
async function readTheLine(page: Page): Promise<void> {
	const chart = page.getByRole('slider', { name: 'Säulenpreis', exact: true });
	const note = page.getByText('letzte 3 Tankstopps in CHF', { exact: true });
	const reading = (text: string) => page.locator('.reading').filter({ hasText: text });
	const [first, middle, last] = ['28. Feb. · 1.800', '3. März · 1.810', '11. März · 1.850'];
	await expect(chart).toHaveCSS('touch-action', 'pan-y');
	await expect(note).toBeVisible();
	if (isDesktop(page)) {
		await chart.hover({ position: { x: 4, y: 40 } });
		await expect(reading(first)).toBeVisible();
		await expect(note).toBeHidden();
		await chart.hover();
		await expect(reading(middle)).toBeVisible();
		await page.mouse.move(0, 0);
	} else {
		// Up and down only scrolls; across chooses, and what was read stays when the finger is lifted.
		await swipe(chart, 10, 60);
		await expect(note).toBeVisible();
		await swipe(chart, -200);
		await expect(reading(first)).toBeVisible();
		await expect(note).toBeHidden();
		await checkPage(page);
		await page.getByRole('heading', { level: 1 }).dispatchEvent('pointerdown');
	}
	await expect(note).toBeVisible();
	await expect(page.locator('.reading:visible')).toHaveCount(0);

	// Tab leads to the newest one.
	await (
		isDesktop(page) ? hero(page) : page.getByRole('link', { name: 'Übersicht', exact: true })
	).focus();
	for (let i = 0; i < 12 && !(await chart.evaluate((c) => c === document.activeElement)); i += 1)
		await page.keyboard.press(isDesktop(page) ? 'Tab' : 'Shift+Tab');
	await expect(reading(last)).toBeVisible();
	await page.keyboard.press('ArrowRight');
	await expect(chart).toHaveAttribute('aria-valuetext', '1.850 CHF/L am 11. März');
	await page.keyboard.press('ArrowLeft');
	await expect(chart).toHaveAttribute('aria-valuetext', '1.810 CHF/L am 3. März');
	await expect(reading(middle)).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(note).toBeVisible();
	await expect(chart).toBeFocused();
	await chart.blur();
}

const boxes = (page: Page) =>
	page
		.getByRole('main')
		.locator('.hero, .tile')
		.evaluateAll((all) =>
			all.map((element) => {
				const { x, y, width, height } = element.getBoundingClientRect();
				return [x, y, width, height].map(Math.round);
			})
		);

test('the dashboard from no stop to many', async ({ page, guard }) => {
	test.setTimeout(180_000);
	await page.clock.setFixedTime(today);
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await skipVehicle(page);
	await expectHome(page);
	const vehicle = await addVehicle(page, 'Kombi', 'CHF');
	await page.reload();

	// No stop: the labelled button, no number anywhere.
	const button = page.getByRole('main').getByRole('link', { name: 'Tankstopp erfassen' });
	await expect(button).toBeVisible();
	await expect(page.getByRole('main').locator('.tile')).toHaveCount(0);

	// One stop, seen when the app comes back to the foreground: no averages, no line.
	const first = await addStop(page, vehicle, ['2026-02-28', '10000', '40', '72.00']);
	await foreground(page);
	await expect(hero(page)).toHaveAttribute('href', `/history/${first}`);
	await expect(hero(page)).toContainText('28. Feb.');
	await expect(hero(page)).toContainText('72.00');
	await expect(hero(page)).toHaveAccessibleName(
		/Voll getankt 40\.00 L Literpreis 1\.800 CHF\/L Verbrauch kein Wert$/
	);
	await expect(button).toHaveCount(0);
	await expect(tile(page, average)).toContainText('braucht zwei Volltankungen');
	await expect(tile(page, average)).toContainText('kein Wert');
	await expect(tile(page, cost)).toContainText('braucht zwei Volltankungen');
	expect(await seen(page, 'Seit dem Tanken')).toBe(
		`Seit dem Tanken 20 Tage${isDesktop(page) ? ' zuletzt am 28. Feb.' : ''}`
	);
	expect(await seen(page, month)).toContain('72.00 CHF');
	await expect(line(page)).toHaveCount(0);
	await checkPage(page);

	// A partial fill is not enough for an average either.
	await addStop(page, vehicle, ['2026-03-03', '10200', '10', '18.10'], { is_full: false });
	await page.reload();
	await expect(hero(page)).toContainText('Teilfüllung');
	await expect(tile(page, average)).toContainText('braucht zwei Volltankungen');
	await expect(line(page)).toBeVisible();

	// The second full tank: averages since the month of the first stop.
	await addStop(page, vehicle, ['2026-03-11', '10500', '25', '46.25']);
	await foreground(page);
	await expect(hero(page)).toHaveAccessibleName(
		/11\. März 46\.25 CHF Voll getankt 25\.00 L Literpreis 1\.850 CHF\/L Verbrauch 7\.0 L\/100\skm$/
	);
	expect(await seen(page, average)).toContain('7.0 L/100 km seit Februar 2026');
	expect(await seen(page, cost)).toContain('12.87 CHF seit Februar 2026');
	expect(await seen(page, 'Seit dem Tanken')).toBe(
		`Seit dem Tanken 9 Tage${isDesktop(page) ? ' zuletzt am 11. März' : ''}`
	);
	expect(await seen(page, month)).toContain('136.35 CHF');
	await expect(line(page)).toHaveAccessibleName(
		'Preis pro Liter an der Säule in CHF: 1.800 am 28. Feb., 1.810 am 3. März, 1.850 am 11. März'
	);
	await readTheLine(page);

	// More than 12 months of data: the averages cover the last 12, 1500 km here.
	await addStop(page, vehicle, ['2025-02-13', '9000', '50', '90.00']);
	await foreground(page);
	await expect(tile(page, average)).toContainText('letzte 12 Monate');
	expect(await seen(page, average)).toContain('5.0 L/100 km');
	expect(await seen(page, cost)).toContain('9.09 CHF');
	await expect(hero(page)).toContainText('11. März');
	await checkPage(page);

	// While loading: the same cards in the same places, without numbers.
	// (At 320 px longer or shorter numbers wrap differently, so this is about 375 px and more.)
	const before = page.viewportSize();
	if (before && before.width < 375) await page.setViewportSize({ width: 375, height: 667 });
	const loaded = await boxes(page);
	// On the desktop the line is part of the teal card.
	expect(loaded).toHaveLength(isDesktop(page) ? 5 : 6);
	let release = () => {};
	const held = new Promise<void>((resolve) => (release = resolve));
	await page.route(summaryRoute, async (route) => {
		await held;
		await route.continue();
	});
	await page.reload();
	// Not by role alone: the area for short messages is a status too.
	await expect(page.getByRole('status').filter({ hasText: /^Zahlen werden geladen$/ })).toHaveCount(
		1
	);
	await expect(hero(page)).toHaveCount(0);
	expect(await page.getByRole('main').locator('.stack').first().innerText()).not.toContain('46.25');
	expect(await boxes(page)).toEqual(loaded);
	await expect(page.getByRole('main').locator('.loading')).toHaveCSS('opacity', '1');
	await checkPage(page);
	release();
	await expect(hero(page)).toBeVisible();
	expect(await boxes(page)).toEqual(loaded);
	await page.unroute(summaryRoute);
	if (before) await page.setViewportSize(before);

	// The server fails: the numbers of the last time with a hint, none if the device has none; "try again" helps.
	guard.allowFailedLoad(summaryPath);
	const fail = () => page.route(summaryRoute, (route) => route.fulfill({ status: 500, body: '' }));
	const retry = page.getByRole('button', { name: 'Erneut versuchen', exact: true });
	await fail();
	await page.reload();
	await expect(page.getByRole('alert')).toContainText('vielleicht nicht mehr aktuell');
	await expect(hero(page)).toContainText('46.25');
	await page.evaluate(
		() =>
			new Promise<void>((done) => {
				const open = indexedDB.open('gefuel');
				open.onsuccess = () => {
					const clearing = open.result.transaction('cache', 'readwrite');
					clearing.objectStore('cache').clear();
					clearing.oncomplete = () => {
						open.result.close();
						done();
					};
				};
			})
	);
	await page.reload();
	await expect(page.getByRole('alert')).toContainText('Die Zahlen konnten nicht geladen werden.');
	await expect(page.getByRole('main').locator('.hero, .tile')).toHaveCount(0);
	await checkPage(page);
	await page.unroute(summaryRoute);
	await retry.click();
	await expect(hero(page)).toBeVisible();
	await expect(page.getByRole('alert')).toHaveCount(0);
	await fail();
	await foreground(page);
	await expect(page.getByRole('alert')).toContainText('vielleicht nicht mehr aktuell');
	await expect(hero(page)).toContainText('46.25');
	await page.unroute(summaryRoute);
	await retry.click();
	await expect(page.getByRole('alert')).toHaveCount(0);

	// Abroad today: the card in euros, the tiles in francs, no line with a single euro price.
	await addStop(page, vehicle, ['2026-03-20', '10900', '20', '35.80'], {
		is_full: false,
		currency: 'EUR',
		fx_rate: '0.94'
	});
	await foreground(page);
	await expect(hero(page)).toHaveAccessibleName(
		/20\. März 35\.80 EUR Teilfüllung 20\.00 L Literpreis 1\.790 EUR\/L Verbrauch kein Wert$/
	);
	expect(await seen(page, 'Seit dem Tanken')).toBe(
		`Seit dem Tanken heute${isDesktop(page) ? ' zuletzt am 20. März' : ''}`
	);
	expect(await seen(page, month)).toContain('170.00 CHF');
	await expect(line(page)).toHaveCount(0);

	// Another vehicle: its own numbers, or none.
	const second = await addVehicle(page, 'Reisebus', 'CZK');
	await page.reload();
	await useVehicle(page, 'Reisebus');
	await expect(page.getByText('Erfasse den ersten Tankstopp für Reisebus.')).toBeVisible();
	await expect(hero(page)).toHaveCount(0);

	// Six of seven stops with large amounts, for the next test.
	for (let i = 1; i <= 7; i += 1) {
		await addStop(page, second, [
			`2026-03-${String(2 * i).padStart(2, '0')}`,
			String(100_000 + 700 * i),
			'310.5',
			`${12_000 + 150 * (i % 3)}.50`
		]);
	}
	await foreground(page);
	await expect(hero(page)).toContainText(/12['’]150\.50/);
	await expect(page.getByText('letzte 6 Tankstopps in CZK', { exact: true })).toBeVisible();
	expect(((await line(page).getAttribute('aria-label')) ?? '').split(' am ')).toHaveLength(7);
});

for (const [locale, texts] of Object.entries({
	'de-CH': {
		user: 'Benutzername',
		password: 'Passwort',
		button: 'Anmelden',
		amount: /12['’]150\.50/
	},
	'en-GB': { user: 'Username', password: 'Password', button: 'Sign in', amount: /12,150\.50/ }
})) {
	test.describe(locale, () => {
		test.use({ locale });

		test('large amounts fit small windows and very large text', async ({ page }) => {
			await page.clock.setFixedTime(today);
			await page.goto('/login');
			await page.getByLabel(texts.user, { exact: true }).fill(newUsername);
			await page.getByLabel(texts.password, { exact: true }).fill(newPassword);
			await page.getByRole('button', { name: texts.button, exact: true }).click();
			await expect(hero(page)).toContainText(texts.amount);
			if (locale === 'en-GB') {
				await expect(tile(page, 'Average consumption')).toContainText('since March 2026');
				await expect(tile(page, 'Average cost of fuel per 100 km')).toContainText('CZK');
				await expect(tile(page, 'Since last fill-up')).toContainText('6 days');
				await expect(tile(page, 'Cost of the last 30 days')).toBeVisible();
				await expect(page.getByText('last 6 fuel stops in CZK', { exact: true })).toBeVisible();
			}
			if (isDesktop(page) && locale === 'de-CH') {
				// The form beside the page takes room from the card: the amount gets smaller and stays clear of the chart.
				await page.goto('/add');
				await expect(page.getByRole('dialog')).toBeVisible();
				for (const width of [1280, 1100]) {
					await page.setViewportSize({ width, height: 800 });
					// The longest amounts of every size; what is measured is the space, not the numbers.
					for (const [size, amount] of [
						['small', "12'150.50"],
						['middle', "1'234.56"],
						['big', '123.45']
					]) {
						const free = await hero(page).evaluate(
							(card, [size, amount]) => {
								const half = card.closest('.halves')?.querySelector('.half');
								const value = half?.querySelector('.value');
								if (!half || !value) return null;
								half.classList.remove('small', 'middle', 'big');
								half.classList.add(size);
								value.textContent = amount;
								const unit = half.querySelector('.unit')?.getBoundingClientRect().right ?? Infinity;
								return (half.nextElementSibling?.getBoundingClientRect().left ?? 0) - unit;
							},
							[size, amount]
						);
						expect(free, `room beside ${amount} at ${width}`).toBeGreaterThan(0);
					}
				}
				// The form would still be there after loading the page again.
				await page.keyboard.press('Escape');
				await expect(page.getByRole('dialog')).toHaveCount(0);
				await page.goto('/');
				await expect(hero(page)).toContainText(texts.amount);
			}
			for (const [width, height, text] of [
				[320, 568, '100%'],
				[375, 667, '100%'],
				[390, 844, '200%'],
				[320, 568, '200%']
			] as const) {
				await page.setViewportSize({ width, height });
				await page.evaluate((size) => {
					document.documentElement.style.fontSize = size;
				}, text);
				await expectNoOverflow(page, `dashboard at ${width}x${height}, text ${text}`);
				// Nothing sticks out of its card or is cut off.
				const out = await page.evaluate(() =>
					[...document.querySelectorAll('main :is(.hero, .tile)')].flatMap((card) => {
						const edge = card.getBoundingClientRect();
						return [...card.querySelectorAll('span:not(.visually-hidden)')]
							.filter((part) => part.getBoundingClientRect().right > edge.right - 8)
							.map((part) => part.textContent);
					})
				);
				expect(out, `cards at ${width}x${height}, text ${text}`).toEqual([]);
				await checkPage(page);
			}
		});
	});
}
