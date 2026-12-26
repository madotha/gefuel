import type { Locator, Page } from '@playwright/test';
import { swipe } from './finger.ts';
import { expect, isDesktop, test } from './fixtures.ts';
import {
	addForm,
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	signIn,
	skipVehicle
} from './totp-flow.ts';

/**
 * The movements, which are off in every other file (tests/fixtures.ts). No test waits by time: what has to be looked at on its way
 * takes a minute here (`pace`), so it is still there. The curves and decisions: src/lib/motion/motion.test.ts. The tests run in this
 * order on one fresh database: the first one signs up.
 */

const SLOW = '60s';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const tab = (page: Page, name: string) =>
	page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name, exact: true });
const pill = (page: Page) => page.getByRole('button', { name: /: Fahrzeug wechseln$/ });
const picker = (page: Page) => page.getByRole('dialog', { name: 'Fahrzeug wählen', exact: true });
const leaving = (page: Page, kind: string) => page.locator(`[data-leaving="${kind}"]`);

/** Sets values of app.css for this page. */
const pace = (page: Page, values: Record<string, string>) =>
	page.evaluate((all) => {
		for (const [name, value] of Object.entries(all))
			document.documentElement.style.setProperty(`--motion-${name}`, value);
	}, values);

const top = async (what: Locator) => (await what.boundingBox())?.y ?? NaN;
const left = async (what: Locator) => (await what.boundingBox())?.x ?? NaN;
/** It stands: nothing moves it any more. */
const stands = (sheet: Locator) => expect(sheet).not.toHaveAttribute('data-moving');

/** What of the page moves right now, the outer part first: how far across, how visible; and whether it is moved at all. */
const turning = (page: Page) =>
	page.locator('[data-page]').evaluateAll((parts) =>
		parts.flatMap((part, at) => {
			if (part.getAnimations().length === 0) return [];
			const { transform, opacity } = getComputedStyle(part);
			const x = transform === 'none' ? null : new DOMMatrix(transform).m41;
			return [{ at, x, faded: Number(opacity) < 1 }];
		})
	);
/** Page changes that take a minute, or are over soon. */
const pages = (page: Page, time: string) =>
	pace(page, {
		'page-in-time': time,
		'page-out-time': time,
		'page-across-time': time,
		'page-in-curve': 'linear',
		'page-out-curve': 'linear'
	});
/** A tap at the place where it is now: `click()` would wait until it stands. */
async function tap(page: Page, what: Locator): Promise<void> {
	await expect(what).toBeVisible();
	const box = await what.boundingBox();
	if (!box) throw new Error('nothing to tap');
	await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}

/** The finger goes down on `what`, by `way` px, and stays there. */
async function pull(page: Page, what: Locator, way: number): Promise<void> {
	const box = await what.boundingBox();
	if (!box) throw new Error('nothing to pull at');
	const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
	await page.mouse.move(x, y);
	await page.mouse.down();
	await page.mouse.move(x, y + way, { steps: 5 });
}
/**
 * A short, fast pull that lets go at once. The page plays it itself, with times of its own: 8 ms for the whole way, however long the machine
 * takes for it. With the real clock a pause of 41 ms between two steps already makes the finger too slow for a flick.
 */
async function flick(what: Locator, way: number): Promise<void> {
	await what.evaluate((element, down) => {
		const { left: x, top: y } = element.getBoundingClientRect();
		const start = performance.now();
		const send = (type: string, by: number, after: number) => {
			const event = new PointerEvent(type, {
				bubbles: true,
				cancelable: true,
				pointerId: 7,
				pointerType: 'touch',
				isPrimary: true,
				clientX: x + 5,
				clientY: y + 5 + by
			});
			Object.defineProperty(event, 'timeStamp', { value: start + after });
			element.dispatchEvent(event);
		};
		send('pointerdown', 0, 0);
		send('pointermove', down / 2, 4);
		send('pointermove', down, 8);
		send('pointerup', down, 8);
	}, way);
}
/** Only the way counts, however fast the test's finger is; or only the speed. */
const byWay = { 'pull-fast': '1000' };
const bySpeed = { 'pull-far': '9' };

async function call(page: Page, path: string, body: unknown): Promise<{ id: string }> {
	const { status, json } = await page.evaluate(
		async ([url, data]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(data)
			});
			return { status: response.status, json: await response.json() };
		},
		[path, body] as const
	);
	expect(status).toBe(201);
	return json;
}

test('signs up; the marker of the navigation glides, and the page does not wait for it', async ({
	page
}) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	const { id } = await call(page, '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	await call(page, '/vehicles', { name: 'Roadster', fuel_type: 'petrol', currency: 'CHF' });
	for (const [day, km] of [
		['01', '10000'],
		['08', '10600']
	])
		await call(page, `/vehicles/${id}/fuel-stops`, {
			occurred_at: `2026-03-${day}T08:00:00+01:00`,
			odometer_km: km,
			volume_l: '40',
			price_entry: 'total',
			pump_total: '70.00',
			station_name: 'Tankhof Lindenau'
		});
	await page.reload();
	await expectHome(page);

	await pace(page, { 'glide-time': SLOW });
	const marker = page.locator('nav [data-gliding] > .marker');
	await tab(page, 'Kosten').click();
	await expect(page).toHaveURL(/\/costs$/);
	await expect(marker).toBeVisible();
	// The next one takes over, and at the normal pace it comes to its end.
	await pace(page, { 'glide-time': '50ms' });
	await tab(page, 'Verlauf').click();
	await expect(page).toHaveURL(/\/history$/);
	await expect(marker).toHaveCount(0);
});

test.describe('the phone', () => {
	test.beforeEach(async ({ page }) => {
		test.skip(isDesktop(page), 'sheets from the bottom');
		await signIn(page, newUsername, newPassword);
	});

	test('a sheet is pulled down: a little, far, fast; its content does not pull it', async ({
		page
	}) => {
		await pace(page, byWay);
		const sheet = picker(page);
		const title = sheet.getByRole('heading', { level: 2 });
		await pill(page).click();
		await stands(sheet);
		const rest = await top(sheet);

		await pull(page, title, 40);
		expect(await top(sheet)).toBeCloseTo(rest + 40, 0);
		await page.mouse.up();
		await stands(sheet);
		expect(await top(sheet)).toBeCloseTo(rest, 0);

		await pull(page, sheet.getByText('Roadster', { exact: true }), 60);
		expect(await top(sheet)).toBeCloseTo(rest, 0);
		await page.mouse.up();
		await expect(sheet).toBeVisible();

		// From the close button too, and that is no tap on it.
		await pull(page, button(page, 'Schließen'), 30);
		await page.mouse.up();
		await stands(sheet);
		await expect(sheet).toBeVisible();

		await pull(page, title, 200);
		await page.mouse.up();
		await expect(sheet).toHaveCount(0);
		await expect(pill(page)).toBeFocused();
		await expect(leaving(page, 'bottom')).toHaveCount(0);

		await pace(page, { 'pull-fast': '0.6', ...bySpeed });
		await pill(page).click();
		await stands(sheet);
		await flick(title, 50);
		await expect(sheet).toHaveCount(0);
		// It went back in the browser's history once, like with the button: the page is still there.
		await expectHome(page);
	});

	test('on its way out it holds nothing, and it comes back from where it is', async ({ page }) => {
		await tab(page, 'Verlauf').click();
		await expect(page).toHaveURL(/\/history$/);
		const sheet = picker(page);
		await pill(page).click();
		await stands(sheet);
		const rest = await top(sheet);

		await pace(page, { 'out-time': SLOW, 'in-time': SLOW });
		await page.keyboard.press('Escape');
		await expect(sheet).toHaveCount(0);
		await expect(leaving(page, 'bottom')).toBeVisible();
		await expect(pill(page)).toBeFocused();
		// Opened again: not from below the window. Only one is there.
		await pill(page).click();
		await expect(sheet).toBeVisible();
		await expect(leaving(page, 'bottom')).toHaveCount(0);
		expect(await top(sheet)).toBeLessThan(rest + 40);

		// The back gesture closes it with the same movement; one more during it goes back a page.
		await page.goBack();
		await expect(sheet).toHaveCount(0);
		await expect(leaving(page, 'bottom')).toBeVisible();
		await page.goBack();
		await expectHome(page);
		await expect(leaving(page, 'bottom')).toBeVisible();
		await tab(page, 'Kosten').click();
		await expect(page).toHaveURL(/\/costs$/);
	});

	test('a deleted entry of the history closes its gap; brought back, the others make room', async ({
		page
	}) => {
		await tab(page, 'Verlauf').click();
		const entries = page.getByRole('main').locator('li a');
		await expect(entries).toHaveCount(2);
		const below = await top(entries.last());
		await pace(page, { 'gap-time': SLOW });
		await swipe(entries.first(), -160);
		await button(page, 'Löschen').click();
		await expect(entries).toHaveCount(1);
		// It has only begun to move up. The rows are loaded again meanwhile, which does not put it anywhere else.
		const undo = button(page, 'Rückgängig');
		await expect(undo).toBeVisible();
		expect(Math.abs((await top(entries)) - below)).toBeLessThan(20);
		// The newer movement takes over and comes to its end.
		await pace(page, { 'gap-time': '50ms' });
		await undo.click();
		await expect(entries).toHaveCount(2);
		await expect.poll(async () => Math.round((await top(entries.last())) - below)).toBe(0);
	});

	test('a page comes in from the right and back from the left, tabs fade, a sheet moves no page', async ({
		page
	}) => {
		await pages(page, SLOW);
		await tab(page, 'Verlauf').click();
		await expect(page).toHaveURL(/\/history$/);
		// No transform at all: what is fixed to the window keeps its place.
		expect(await turning(page)).toEqual([{ at: 0, x: null, faded: true }]);

		await pages(page, '50ms');
		await tab(page, 'Kosten').click();
		await expect(page).toHaveURL(/\/costs$/);
		await tab(page, 'Verlauf').click();
		await expect(page).toHaveURL(/\/history$/);
		await expect.poll(() => turning(page)).toEqual([]);

		// Something to scroll, whatever the page holds.
		await page.evaluate(() => {
			document.body.style.minHeight = '300vh';
			scrollTo(0, 60);
		});
		await pages(page, SLOW);
		await page.getByRole('main').locator('li a').first().click();
		await expect(page).toHaveURL(/\/history\/.+/);
		const [coming] = await turning(page);
		expect(coming?.x).toBeGreaterThan(0);
		expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);

		// Nobody waits: the tap during the movement counts, and the next movement takes its place.
		await tap(page, button(page, 'Zurück'));
		await expect(page).toHaveURL(/\/history$/);
		// Going back the address is there before the page: until then the movement from the right goes on.
		await expect.poll(async () => (await turning(page))[0]?.x ?? 0).toBeLessThan(0);
		// Where the list was, and the bar is at the top of the window although the page that carries it is scrolled.
		expect(await page.evaluate(() => scrollY)).toBe(60);
		const bar = page.getByRole('main').locator('header');
		expect(await top(bar)).toBeCloseTo(0, 0);
		await page.evaluate(() => scrollTo(0, 90));
		await expect.poll(async () => Math.round(await top(bar))).toBe(0);

		await pages(page, '50ms');
		await tab(page, 'Kosten').click();
		await expect(page).toHaveURL(/\/costs$/);
		await expect.poll(() => turning(page)).toEqual([]);
		await pages(page, SLOW);
		await pill(page).click();
		await stands(picker(page));
		expect(await turning(page)).toEqual([]);
		await page.goBack();
		await expect(picker(page)).toHaveCount(0);
		expect(await turning(page)).toEqual([]);

		// A swipe that the browser has shown itself.
		await page.evaluate(() =>
			Object.defineProperty(PopStateEvent.prototype, 'hasUAVisualTransition', { get: () => true })
		);
		await page.goBack();
		await expect(page).toHaveURL(/\/history$/);
		expect(await turning(page)).toEqual([]);
	});

	test('with reduced motion everything is where it ends at once', async ({ page }) => {
		await page.emulateMedia({ reducedMotion: 'reduce' });
		await pace(page, { ...byWay, 'in-time': SLOW, 'out-time': SLOW, 'glide-time': SLOW });
		await pages(page, SLOW);
		const sheet = picker(page);
		await pill(page).click();
		await stands(sheet);
		const rest = await top(sheet);
		const title = sheet.getByRole('heading', { level: 2 });
		await pull(page, title, 40);
		await page.mouse.up();
		await stands(sheet);
		expect(await top(sheet)).toBeCloseTo(rest, 0);
		await pull(page, title, 200);
		await page.mouse.up();
		await expect(sheet).toHaveCount(0);
		await expect(leaving(page, 'bottom')).toHaveCount(0);
		await tab(page, 'Verlauf').click();
		await expect(page).toHaveURL(/\/history$/);
		await expect(page.locator('[data-gliding]')).toHaveCount(0);
		expect(await turning(page)).toEqual([]);
	});

	test('the form for a new stop is pulled down anywhere: empty it closes, with something typed it asks', async ({
		page
	}) => {
		await tab(page, 'Kosten').click();
		await expect(page).toHaveURL(/\/costs$/);
		const form = addForm(page);
		const litres = form.getByLabel('Liter', { exact: true });
		// From the tap to the first field the focus is never on anything without a keyboard: iOS would close it.
		await page.evaluate(() => {
			const seen = ((window as unknown as { seen: string[] }).seen = []) as string[];
			addEventListener('focusin', ({ target }) => seen.push((target as Element).tagName));
		});
		await tab(page, 'Tankstopp erfassen').click();
		await expect(litres).toBeFocused();
		expect(
			await page.evaluate(() =>
				(window as unknown as { seen: string[] }).seen.filter((name) => name !== 'A')
			)
		).toEqual(['INPUT', 'INPUT']);
		await stands(form);
		// The page is still there, and in sight above it.
		await expect(page).toHaveURL(/\/costs$/);
		const rest = await top(form);
		expect(rest).toBeGreaterThan(20);
		expect(rest).toBeLessThan(60);

		await pace(page, byWay);
		await swipe(litres, 0, 400);
		await expect(form).toHaveCount(0);
		await expect(page).toHaveURL(/\/costs$/);
		await expect(tab(page, 'Tankstopp erfassen')).toBeFocused();

		await tab(page, 'Tankstopp erfassen').click();
		await litres.fill('41');
		await stands(form);
		// Further down the same way is one back to its top, also at its title bar.
		await form.evaluate((sheet) => sheet.scrollTo(0, 120));
		for (const part of [form.getByRole('switch').first(), form.locator('.top')]) {
			await swipe(part, 0, 400);
			await expect(form).not.toHaveAttribute('data-moving');
			expect(await top(form)).toBeCloseTo(rest, 0);
		}
		await form.evaluate((sheet) => sheet.scrollTo(0, 0));
		await swipe(form.getByRole('switch').first(), 0, 400);
		const question = page.getByRole('dialog', { name: 'Eingaben verwerfen?', exact: true });
		await expect(question).toBeVisible();
		await stands(form);
		expect(await top(form)).toBeCloseTo(rest, 0);
		// The question can be pulled away, too: that is "stay".
		await stands(question);
		await pull(page, question.getByRole('heading', { level: 2 }), 200);
		expect(await top(form)).toBeCloseTo(rest, 0);
		await page.mouse.up();
		await expect(question).toHaveCount(0);
		await expect(litres).toHaveValue('41');

		// Saved, it leads to the dashboard, wherever it was opened.
		await form.getByRole('textbox', { name: 'Bezahlter Preis', exact: true }).fill('72');
		await form.getByLabel('Kilometerstand', { exact: true }).fill('11200');
		await form.getByRole('button', { name: 'Speichern', exact: true }).click();
		await expectHome(page);
		await expect(page.locator('.messages').getByText(/^Gespeichert: 72[.,]00 CHF/)).toBeVisible();
	});
});

test('a real finger scrolls the form for a new stop, and pulls it down only from its very top', async ({
	page,
	browserName
}) => {
	test.skip(!isDesktop(page) || browserName !== 'chromium', 'only here the test has a real finger');
	await page.setViewportSize({ width: 390, height: 700 });
	await signIn(page, newUsername, newPassword);
	const session = await page.context().newCDPSession(page);
	await session.send('Emulation.setTouchEmulationEnabled', { enabled: true });
	const finger = async (from: number, to: number) => {
		const send = (type: 'touchStart' | 'touchMove' | 'touchEnd', y?: number) =>
			session.send('Input.dispatchTouchEvent', {
				type,
				touchPoints: y === undefined ? [] : [{ x: 60, y }]
			});
		await send('touchStart', from);
		for (let step = 1; step <= 10; step += 1)
			await send('touchMove', from + ((to - from) * step) / 10);
		await send('touchEnd');
	};
	const form = addForm(page);
	const scrolled = () => form.evaluate((sheet) => sheet.scrollTop);
	/** The finger scrolls, and the form has come to rest: it runs on for a while after the finger let go. */
	const scrolls = async (from: number, to: number) => {
		const rests = await form.evaluateHandle((sheet) => ({
			end: new Promise((done) => sheet.addEventListener('scrollend', done, { once: true }))
		}));
		await finger(from, to);
		await rests.evaluate(async ({ end }) => void (await end));
	};
	await tab(page, 'Tankstopp erfassen').click();
	await stands(form);
	const rest = await top(form);
	// Only the way counts, however fast the test's finger is.
	await pace(page, byWay);
	await scrolls(480, 180);
	const down = await scrolled();
	expect(down).toBeGreaterThan(150);
	await scrolls(200, 300);
	expect(await scrolled()).toBeLessThan(down - 50);
	expect(await scrolled()).toBeGreaterThan(0);
	expect(await top(form)).toBeCloseTo(rest, 0);
	await form.evaluate((sheet) => sheet.scrollTo(0, 0));
	await finger(200, 500);
	await expect(form).toHaveCount(0);
	await expectHome(page);
});

test('the desktop: a stop slides in and out at the right edge, messages leave, nothing is pulled', async ({
	page
}) => {
	test.skip(!isDesktop(page), 'sheets at the right edge');
	await signIn(page, newUsername, newPassword);
	await tab(page, 'Verlauf').click();
	const row = page.locator('table a[data-stop]').first();
	const sheet = page.locator('dialog.beside[open]');
	await row.click();
	await expect(sheet).toContainText('Tankhof Lindenau');
	await stands(sheet);
	const rest = await left(sheet);
	await pull(page, sheet.getByRole('heading', { level: 2 }).first(), 300);
	await page.mouse.up();
	await expect(sheet).toBeVisible();
	expect(await top(sheet)).toBe(0);

	// Its page is gone at once; the picture that slides out still shows the stop, and the table is usable.
	await pace(page, { 'out-time': SLOW, 'in-time': SLOW });
	await page.keyboard.press('Escape');
	await expect(page).toHaveURL(/\/history$/);
	await expect(sheet).toHaveCount(0);
	await expect(leaving(page, 'right')).toContainText('Tankhof Lindenau');
	await row.click();
	await expect(sheet).toBeVisible();
	await expect(leaving(page, 'right')).toHaveCount(0);
	expect(await left(sheet)).toBeLessThan(rest + 40);

	// A message leaves the same way. The sheet has to stand for the tap on its button.
	await pace(page, { 'in-time': '50ms', 'out-time': '50ms' });
	await page.keyboard.press('Escape');
	// Opened again before, it would be the same sheet, still on its slow way.
	await expect(sheet).toHaveCount(0);
	await row.click();
	await stands(sheet);
	await pace(page, { 'out-time': SLOW });
	await sheet.getByRole('button', { name: 'Löschen', exact: true }).click();
	const messages = page.locator('.messages');
	await expect(messages.getByRole('button', { name: 'Rückgängig', exact: true })).toBeVisible();
	await messages.getByRole('button', { name: 'Schließen', exact: true }).click();
	await expect(messages.getByRole('button')).toHaveCount(0);
	await expect(leaving(page, 'toast')).toBeVisible();
});

test('the desktop: beside the table and from section to section only what changes moves', async ({
	page
}) => {
	test.skip(!isDesktop(page), 'the table and the list of "More"');
	await signIn(page, newUsername, newPassword);
	await tab(page, 'Verlauf').click();
	const row = page.locator('table a[data-stop]').first();
	await expect(row).toBeVisible();
	await expect.poll(() => turning(page)).toEqual([]);
	await pages(page, SLOW);
	await row.click();
	await expect(page.locator('dialog.beside[open]')).toContainText('Tankhof Lindenau');
	expect(await turning(page)).toEqual([]);

	await tab(page, 'Mehr').click();
	await expect(page).toHaveURL(/\/more$/);
	expect(await turning(page)).toEqual([{ at: 0, x: null, faded: true }]);
	const list = page.getByRole('navigation', { name: 'Mehr', exact: true });
	await list.getByRole('link', { name: 'Über Gefuel', exact: true }).click();
	await expect(page).toHaveURL(/\/about$/);
	expect(await turning(page)).toEqual([{ at: 1, x: null, faded: true }]);
});
