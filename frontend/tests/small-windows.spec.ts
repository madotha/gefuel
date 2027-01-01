import type { Locator, Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, test } from './fixtures.ts';
import { countGeneral, sessionFresh, sessionTight } from './limits.ts';
import {
	acceptElsewhere,
	addForm,
	freshInstance,
	newPassword,
	newUsername,
	signedIn
} from './totp-flow.ts';

/**
 * Small windows and very large text: nothing sticks out or is cut off, and everything can be read and tapped. Only the
 * layout: what the pages do has its tests in the files of their own. The full check on GitHub runs this, not the short one
 * (areas.txt), on one phone and on the desktop's browser: the windows are the same everywhere.
 */

type Session = Awaited<ReturnType<ReturnType<Page['context']>['cookies']>>;
let session: Session = [];

test.beforeEach(async ({ page }) => {
	// The windows ask for many pages in a short time: a new session before the server's limit for one is reached.
	countGeneral(page.context());
	if (session.length > 0 && !sessionTight()) {
		await page.context().addCookies(session);
		return;
	}
	if (session.length > 0) {
		await signedIn(page, newUsername, newPassword);
		session = await page.context().cookies();
		sessionFresh();
		return;
	}
	// After a failed test a new worker goes on with the same database.
	if (process.env.TEST_WORKER_INDEX === '0') await freshInstance(page);
	else await signedIn(page, newUsername, newPassword);
	session = await page.context().cookies();
});

const button = (scope: Page | Locator, name: string) =>
	scope.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const pageTitle = (page: Page, name: string) =>
	page.getByRole('heading', { level: 1, name, exact: true });
const sheet = (page: Page) => page.getByRole('dialog');

/** Calls the API as the signed-in user. */
async function call(page: Page, method: string, path: string, body?: unknown) {
	const answer = await page.evaluate(
		async ([verb, url, json]) => {
			const response = await fetch(`/api/v1${url}`, {
				method: verb as string,
				...(json === undefined
					? {}
					: { headers: { 'content-type': 'application/json' }, body: JSON.stringify(json) })
			});
			const text = await response.text();
			return { ok: response.ok, text };
		},
		[method, path, body] as const
	);
	expect(answer.ok, `${method} ${path}: ${answer.text}`).toBe(true);
	return answer.text ? JSON.parse(answer.text) : null;
}

/** A new vehicle that the app shows from now on; the page has to be one of the app. */
async function useNewVehicle(page: Page, more: object): Promise<string> {
	await page.goto('/');
	const { id } = await call(page, 'POST', '/vehicles', {
		fuel_type: 'petrol',
		currency: 'CHF',
		...more
	});
	await call(page, 'PATCH', '/me', { default_vehicle_id: id });
	return id;
}

const log = (page: Page, vehicle: string, day: string, km: number, more: object = {}) =>
	call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: `${day}T12:00:00+01:00`,
		odometer_km: String(km),
		volume_l: '35',
		price_entry: 'total',
		pump_total: '60.00',
		...more
	});

type Window = readonly [width: number, height: number, text: string];
const SMALL: Window[] = [
	[320, 568, '100%'],
	[375, 667, '200%'],
	[320, 568, '200%']
];

/** Opens `path` in each window and hands over how to name it in a message. */
async function inWindows(
	page: Page,
	path: string,
	windows: Window[],
	check: (at: string, window: Window) => Promise<void>
): Promise<void> {
	for (const window of windows) {
		const [width, height, text] = window;
		await page.setViewportSize({ width, height });
		await page.goto(path);
		await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
		await page.evaluate((size) => {
			document.documentElement.style.fontSize = size;
		}, text);
		await check(`at ${width}x${height}, text ${text}`, window);
	}
}

test('fuel stops: the history, a stop, its form and the question before leaving it', async ({
	page
}) => {
	const vehicle = await useNewVehicle(page, { name: 'Kleinwagen' });
	await log(page, vehicle, '2025-04-01', 1000);
	await log(page, vehicle, '2025-04-10', 1500, {
		currency: 'EUR',
		fx_rate: '0.94',
		coupon_per_l: '0.05',
		station_name: 'Teststation Süd',
		station_lat: '3',
		station_lon: '4',
		tags: ['eins, zwei', 'drei'],
		note: 'Von anderswo'
	});
	await log(page, vehicle, '2025-04-20', 2000);
	const rows = page.getByRole('main').locator('a[href^="/history/"]');
	await inWindows(page, '/history', SMALL, async (at) => {
		await expect(rows).toHaveCount(3);
		await expectNoOverflow(page, `history ${at}`);
		await checkPage(page);
		await rows.nth(1).click();
		await expect(page.getByRole('main').getByText('Teststation Süd')).toBeVisible();
		await expectNoOverflow(page, `stop ${at}`);
		await checkPage(page);
		await button(page, 'Bearbeiten').click();
		await expect(button(page, 'Meinen Standort verwenden')).toBeVisible();
		await expectNoOverflow(page, `form ${at}`);
		await checkPage(page);
		await field(page, 'Notiz').fill('Neu');
		await button(page, 'Abbrechen').click();
		const question = page.getByRole('dialog', { name: 'Änderungen verwerfen?', exact: true });
		await expect(question).toBeVisible();
		await expectNoOverflow(page, `question ${at}`);
		await button(question, 'Verwerfen').click();
		await expect(pageTitle(page, 'Tankstopp')).toBeVisible();
	});
});

test('the form for a new stop, with every field open', async ({ page, browserName }) => {
	await useNewVehicle(page, { name: 'Kombi' });
	await inWindows(
		page,
		'/add',
		[
			[320, 568, '100%'],
			[375, 667, '100%'],
			[390, 844, '200%'],
			[320, 568, '200%']
		],
		async (at, [width, , text]) => {
			await field(page, 'Liter').fill('42.2');
			await field(page, 'Bezahlter Preis').fill('78.45');
			await field(page, 'Kilometerstand').fill('50700');
			if (!(await page.locator('details').evaluate((d: HTMLDetailsElement) => d.open)))
				await page.locator('summary').click();
			await expectNoOverflow(page, at);
			await checkPage(page);
			// Which vehicle it is stays in view, also at the end of the form.
			await field(page, 'Notiz').scrollIntoViewIfNeeded();
			const pill = button(addForm(page), 'Kombi: Fahrzeug wechseln');
			await expect(pill).toBeInViewport({ ratio: 1 });
			const cut = await pill
				.locator('span')
				.evaluate((name) => name.scrollWidth - name.clientWidth);
			// Firefox sets this name a little wider: at the most extreme size its last letter gives way to the dots.
			expect(cut, `the vehicle's name ${at}`).toBeLessThanOrEqual(
				browserName === 'firefox' ? 4 : 1
			);
			// With very large text on the smallest phone the footer stands at the end of the form.
			const save = page.locator('.footer button[type=submit]');
			if (width === 320 && text === '200%') await save.scrollIntoViewIfNeeded();
			await expect(save).toBeInViewport({ ratio: 1 });
			await button(page, 'Abbrechen').click();
			await button(page, 'Verwerfen').click();
			await expect(addForm(page)).toHaveCount(0);
		}
	);
});

const kindRow = (page: Page) => page.getByRole('button', { name: /^Fahrzeugart / });
const kinds = (page: Page) => page.getByRole('dialog', { name: 'Fahrzeugart', exact: true });

test('a vehicle: its page, its form, the types and the question before deleting it', async ({
	page
}) => {
	const vehicle = await useNewVehicle(page, {
		name: 'Kombi',
		vehicle_kind: 'motorbike',
		fuel_type: 'other',
		fuel_type_other: 'HVO100',
		tank_capacity_l: '55.5',
		purchase_date: '2024-02-29',
		purchase_odometer_km: '12345'
	});
	await inWindows(page, `/vehicles/${vehicle}`, SMALL, async (at) => {
		await expect(pageTitle(page, 'Kombi')).toBeVisible();
		await expectNoOverflow(page, `vehicle ${at}`);
		await button(page, 'Angaben bearbeiten').click();
		await expect(field(page, 'Welcher Treibstoff? (optional)')).toHaveValue('HVO100');
		await expectNoOverflow(page, `form ${at}`);
		await checkPage(page);
		await button(page, 'Abbrechen').click();
		await button(page, 'Fahrzeug löschen').click();
		await expectNoOverflow(page, `dialog ${at}`);
		await checkPage(page);
		await button(page, 'Schließen').click();
		await expect(sheet(page)).toHaveCount(0);
	});
});

test('the vehicle types scroll inside their sheet, and the chosen one is in view', async ({
	page
}) => {
	const windows: Window[] = [...SMALL, [375, 667, '100%']];
	await inWindows(page, '/vehicles/new', windows, async (at, [, height]) => {
		const other = kinds(page).getByRole('radio', { name: 'Andere', exact: true });
		// Chosen first: the last one of all.
		await kindRow(page).click();
		await other.click();
		await expect(kinds(page)).toHaveCount(0);
		await kindRow(page).click();
		await expect(other, at).toBeInViewport();
		const box = await kinds(page).boundingBox();
		expect(box?.height, at).toBeLessThanOrEqual(height * 0.88 + 1);
		await expectNoOverflow(page, at);
		// No name is wider than its tile.
		const cut = await kinds(page)
			.getByRole('radio')
			.evaluateAll((tiles) =>
				tiles
					.filter((tile) => tile.scrollWidth > tile.clientWidth)
					.map((tile) => tile.textContent?.trim())
			);
		expect(cut, at).toEqual([]);
		await checkPage(page);
	});
});

test('a long plate is cut where it only names the vehicle, never in its own section', async ({
	page
}) => {
	const long = 'WOB-LT 1234 H 04-10X';
	const several = await useNewVehicle(page, { name: 'Familienkombi' });
	for (const plate of ['ZH 123 456', 'ZH 7', 'ZH 8']) {
		await call(page, 'POST', `/vehicles/${several}/plates`, { plate });
	}
	const old = await useNewVehicle(page, { name: 'Oldtimer', vehicle_kind: 'tractor' });
	await call(page, 'POST', `/vehicles/${old}/plates`, { plate: long });
	const cut = (place: Locator) =>
		place
			.getByText(long, { exact: true })
			.evaluate((element) => element.scrollWidth > element.clientWidth);
	const row = (name: string) =>
		page.getByRole('main').getByRole('link', { name: new RegExp(`^${name} `) });

	await inWindows(page, `/vehicles/${old}`, SMALL, async (at) => {
		await expect(pageTitle(page, 'Oldtimer')).toBeVisible();
		await expectNoOverflow(page, `vehicle with a long plate ${at}`);
		expect(await cut(page.getByRole('list').filter({ hasText: long }))).toBe(false);
		await checkPage(page);
	});
	await inWindows(page, '/vehicles', SMALL, async (at, [, , text]) => {
		await expect(row('Oldtimer')).toBeVisible();
		await expectNoOverflow(page, `list with plates ${at}`);
		if (text === '200%') expect(await cut(row('Oldtimer'))).toBe(true);
		await expect(row('Familienkombi').getByText('+2', { exact: true })).toBeVisible();
		await checkPage(page);
	});
});

test('sharing with one of 200 people, also above the on-screen keyboard', async ({ page }) => {
	const vehicle = await useNewVehicle(page, { name: 'Leihwagen' });
	await call(page, 'PUT', '/admin/instance', {
		instance_name: 'Gefuel',
		default_language: 'de',
		default_currency: 'CHF',
		share_from_list: true,
		share_by_link: true
	});
	const { link } = await call(page, 'POST', '/invitations', { note: null });
	const password = 'a long sentence for lea';
	await acceptElsewhere(page, link, { username: 'lea', display_name: 'Lea Muster', password });
	const { users } = await call(page, 'GET', `/vehicles/${vehicle}/member-candidates?search=lea`);
	await call(page, 'POST', `/vehicles/${vehicle}/members`, {
		user_id: users[0].user_id,
		role: 'member'
	});

	// 200 accounts would take 20 minutes to make: the server's first page of them.
	const everyone = Array.from({ length: 50 }, (_, i) => ({
		user_id: `0190f5d4-0000-7000-8000-${String(i).padStart(12, '0')}`,
		display_name: i === 7 ? 'Maximiliane-Alexandra Schlatter-von Hohenstein' : `Person ${i + 1}`,
		username: null
	}));
	await page.route('**/member-candidates*', (route) =>
		route.fulfill({ json: { users: everyone, more: true } })
	);
	const member = page.locator('.sharing > section').getByRole('button', { name: /^Lea Muster/ });
	const open: [string, () => Promise<void>][] = [
		['add a person', () => button(page, 'Person hinzufügen').click()],
		['create a link', () => button(page, 'Link erstellen').click()],
		['a member', () => member.click()]
	];
	const windows = SMALL.filter(([width]) => width === 320);
	await inWindows(page, `/vehicles/${vehicle}`, windows, async (at, [, height]) => {
		await expect(member).toBeVisible();
		await expectNoOverflow(page, `the vehicle's page ${at}`);
		await checkPage(page);
		for (const [what, tap] of open) {
			await tap();
			await expect(sheet(page)).toBeVisible();
			if (what === 'add a person') {
				await expect(sheet(page).locator('.person')).toHaveCount(50);
				await expect(
					sheet(page).getByText('Die ersten 50 Personen.', { exact: false })
				).toBeVisible();
			}
			// The sheet slides in from below the window.
			await expect
				.poll(async () => {
					const box = await sheet(page).boundingBox();
					return box === null ? null : Math.round(box.y + box.height);
				})
				.toBe(height);
			await expectNoOverflow(page, `${what} ${at}`);
			await checkPage(page);
			await page.keyboard.press('Escape');
			await expect(sheet(page)).toBeHidden();
		}
	});

	// The keyboard is open: the search, someone from the list and the button are all within reach above it.
	await page.setViewportSize({ width: 390, height: 844 });
	await page.goto(`/vehicles/${vehicle}`);
	await button(page, 'Person hinzufügen').click();
	await expect(sheet(page).locator('.person')).toHaveCount(50);
	await page.evaluate(() => {
		const visual = window.visualViewport as VisualViewport;
		Object.defineProperty(visual, 'height', { configurable: true, get: () => 544 });
		visual.dispatchEvent(new Event('resize'));
	});
	const inView = async (what: Locator) => {
		const box = await what.boundingBox();
		return box !== null && box.y >= 0 && box.y + box.height <= 544;
	};
	await expect.poll(() => inView(sheet(page).getByRole('searchbox'))).toBe(true);
	await expect.poll(() => inView(sheet(page).locator('.person').first())).toBe(true);
	await expect.poll(() => inView(button(page, 'Person wählen'))).toBe(true);
});

// One test for each window: together they load 48 pages, too many for one test on a busy machine.
for (const window of [
	[320, 568, '100%'],
	[375, 667, '100%'],
	[390, 844, '200%'],
	[320, 568, '200%']
] as Window[])
	test(`every main page and the vehicle sheet at ${window[0]}x${window[1]}, text ${window[2]}`, async ({
		page
	}) => {
		await useNewVehicle(page, { name: 'Erstwagen' });
		await useNewVehicle(page, { name: 'Zweitwagen' });
		for (const path of [
			'/',
			'/history',
			'/more',
			'/vehicles',
			'/vehicles/new',
			'/settings',
			'/admin',
			'/admin/users',
			'/admin/access',
			'/admin/map',
			'/add'
		])
			await inWindows(page, path, [window], async (at) => {
				if (path === '/add') await expect(addForm(page)).toBeVisible();
				await expectNoOverflow(page, `${path} ${at}`);
			});
		// The form would still be there after loading the page again.
		await page.keyboard.press('Escape');
		await expect(addForm(page)).toHaveCount(0);
		await inWindows(page, '/', [window], async (at) => {
			await button(page, 'Zweitwagen: Fahrzeug wechseln').click();
			await expect(
				page.getByRole('dialog', { name: 'Fahrzeug wählen', exact: true })
			).toBeVisible();
			await expectNoOverflow(page, `vehicle sheet ${at}`);
			await checkPage(page);
		});
	});
