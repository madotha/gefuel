import type { BrowserContext, Page, Request } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, newDevice, test } from './fixtures.ts';
import {
	expectHome,
	firstRunToTotpStep,
	newPassword,
	newUsername,
	openMore,
	signIn,
	skipVehicle
} from './totp-flow.ts';

/**
 * "What's new" after an update and the card about installing the app. Which one shows when is a pure function with unit tests
 * (src/lib/dashboard/extra.test.ts); here is what needs a browser. The tests run in this order on one fresh database: the
 * first one signs up.
 */

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const news = (page: Page) => page.getByRole('dialog', { name: /^Neu in / });
const card = (page: Page) => page.getByRole('region', { name: 'Gefuel als App', exact: true });
const steps = (page: Page) => page.getByRole('main').getByRole('heading', { level: 2 });

/** What the server knows of the account, as far as a new account cannot have it. */
interface Account {
	/** The list of the running release was closed: from then on the server's own answer counts. */
	newsClosed: boolean;
	/** As if "Not now" had never been said. */
	hintOpen?: boolean;
}

/**
 * New accounts have seen the news and are younger than a day. This device gets the server's answers as for an account
 * from before the update; everything it saves goes to the server.
 */
async function asBeforeTheUpdate(context: BrowserContext, account: Account): Promise<void> {
	await context.route(
		(url) => url.pathname === '/api/v1/me',
		async (route) => {
			const response = await route.fetch();
			if (!response.ok()) return route.fulfill({ response });
			if (route.request().postDataJSON()?.news_seen) account.newsClosed = true;
			const me = await response.json();
			const twoDaysAgo = new Date(Date.now() - 48 * 60 * 60_000).toISOString();
			return route.fulfill({
				response,
				json: {
					...me,
					created_at: twoDaysAgo,
					news_seen: account.newsClosed ? me.news_seen : '0.5.1',
					install_hint_closed_at: account.hintOpen ? null : me.install_hint_closed_at
				}
			});
		}
	);
}

const saves = (field: string) => (request: Request) =>
	request.method() === 'PATCH' && request.postDataJSON()?.[field] !== undefined;

/** The dashboard with its numbers: by then the sheet or the card is there, or does not come. */
async function openDashboard(page: Page): Promise<void> {
	await page.goto('/');
	await expectStop(page);
}
const expectStop = (page: Page) =>
	expect(page.getByRole('main').getByText('70.00', { exact: true }).first()).toBeVisible();

test('the news once per person and not over the form; then the card, its steps, and "Not now" for every device', async ({
	page,
	context,
	browser
}) => {
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await skipVehicle(page);
	await expectHome(page);
	const made = await page.evaluate(async () => {
		const post = (path: string, body: unknown) =>
			fetch(`/api/v1${path}`, {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(body)
			});
		const vehicle = await (
			await post('/vehicles', { name: 'Kombi', fuel_type: 'petrol', currency: 'CHF' })
		).json();
		const stop = await post(`/vehicles/${vehicle.id}/fuel-stops`, {
			occurred_at: '2026-03-01T08:00:00+01:00',
			odometer_km: '10000',
			volume_l: '40',
			price_entry: 'total',
			pump_total: '70.00'
		});
		return stop.status;
	});
	expect(made).toBe(201);
	// A new account: everything is new, nothing is said.
	await openDashboard(page);
	await expect(news(page)).toHaveCount(0);
	await expect(card(page)).toHaveCount(0);

	const account: Account = { newsClosed: false };
	await asBeforeTheUpdate(context, account);
	await page.goto('/add');
	await expect(page.getByLabel('Liter', { exact: true })).toBeVisible();
	await expect(news(page)).toHaveCount(0);
	// On the desktop the form is a sheet over the dashboard and would still be there after loading it again.
	const form = page.getByRole('dialog', { name: 'Neuer Tankstopp', exact: true });
	if (await form.isVisible()) {
		await page.keyboard.press('Escape');
		await expect(form).toBeHidden();
		// Not now either: it would come under a finger that is on its way to something else.
		await expect(news(page)).toHaveCount(0);
	}

	await page.goto('/');
	await expect(news(page)).toBeVisible();
	await expect(news(page).getByRole('heading', { level: 2 })).toBeFocused();
	// Which lines there are changes with every release; who sees which one: news.test.ts.
	await expect(news(page).getByRole('listitem').first()).toBeVisible();
	await expect(card(page)).toHaveCount(0);
	await checkPage(page);
	// Also in a small window, without scrolling.
	await expect(button(page, 'Alles klar')).toBeInViewport({ ratio: 1 });
	const [saved] = await Promise.all([
		page.waitForRequest(saves('news_seen')),
		button(page, 'Alles klar').click()
	]);
	expect((await saved.response())?.status()).toBe(200);
	await expect(news(page)).toHaveCount(0);
	// The card waits for a later visit.
	await openMore(page);
	await page
		.getByRole('navigation', { name: 'Hauptnavigation', exact: true })
		.getByRole('link', { name: 'Übersicht', exact: true })
		.click();
	await expectStop(page);
	await expect(news(page)).toHaveCount(0);
	await expect(card(page)).toHaveCount(0);

	// Another device: no news again; the card on a phone, never on a computer.
	const other = await newDevice(browser);
	await asBeforeTheUpdate(other, account);
	const second = await other.newPage();
	await signIn(second, newUsername, newPassword);
	await expectStop(second);
	await expect(news(second)).toHaveCount(0);
	if (isDesktop(page)) {
		await expect(card(second)).toHaveCount(0);
	} else {
		await expect(card(second)).toBeVisible();
		await checkPage(second);
		await card(second).getByRole('link', { name: 'So geht’s', exact: true }).click();
		await expect(second).toHaveURL(/\/install$/);
		await expect(steps(second)).toHaveText(['Dein Gerät: iPhone und iPad', 'Android', 'Computer']);
		await button(second, 'Zurück').click();
		await expectHome(second);
		await Promise.all([
			second.waitForResponse((response) => saves('install_hint_closed')(response.request())),
			button(second, 'Nicht jetzt').click()
		]);
		await expect(card(second)).toHaveCount(0);
		await expect(second.getByRole('heading', { level: 1 })).toBeFocused();
		await openDashboard(page);
		await expect(card(page)).toHaveCount(0);
	}
	await other.unrouteAll({ behavior: 'ignoreErrors' });
	await other.close();
	await context.unrouteAll({ behavior: 'ignoreErrors' });
});

test('the page with the steps: under "More", and "Install now" where the browser offers it', async ({
	page
}) => {
	await signIn(page, newUsername, newPassword);
	await openMore(page);
	const entry = page.getByRole('link', { name: 'Als App installieren', exact: true });
	await entry.click();
	await expect(page.getByRole('heading', { level: 1, name: 'Als App installieren' })).toBeVisible();
	await expect(steps(page).first()).toHaveText(
		isDesktop(page) ? 'Dein Gerät: Computer' : 'Dein Gerät: iPhone und iPad'
	);
	await expect(button(page, 'Jetzt installieren')).toHaveCount(0);
	await checkPage(page);

	// The browser's offer, as Chrome sends it.
	await page.evaluate(() => {
		const offer = Object.assign(new Event('beforeinstallprompt', { cancelable: true }), {
			prompt: async () => void window.dispatchEvent(new Event('appinstalled'))
		});
		window.dispatchEvent(offer);
	});
	await button(page, 'Jetzt installieren').click();
	await expect(page.getByRole('status').filter({ hasText: 'als App installiert' })).toBeVisible();
	await expect(button(page, 'Jetzt installieren')).toHaveCount(0);
	await checkPage(page);

	await page.setViewportSize({ width: 320, height: 568 });
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
	});
	await expectNoOverflow(page, 'install at 320, text 200%');
});

test('the installed app: no card and no entry, and the browser needs no hint any more', async ({
	page,
	context
}) => {
	await context.addInitScript(() => {
		const real = window.matchMedia.bind(window);
		window.matchMedia = (query) =>
			real(query === '(display-mode: standalone)' ? '(min-width: 0px)' : query);
	});
	await asBeforeTheUpdate(context, { newsClosed: true, hintOpen: true });
	const [told] = await Promise.all([
		page.waitForRequest(saves('install_hint_closed')),
		signIn(page, newUsername, newPassword)
	]);
	expect((await told.response())?.status()).toBe(200);
	await expectStop(page);
	await expect(card(page)).toHaveCount(0);
	await openMore(page);
	await expect(page.getByRole('link', { name: /^Über Gefuel/ })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Als App installieren', exact: true })).toHaveCount(
		0
	);
	await context.unrouteAll({ behavior: 'ignoreErrors' });
});
