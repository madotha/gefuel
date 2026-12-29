import type { Page } from '@playwright/test';
import {
	checkPage,
	expect,
	expectNoOverflow,
	isDesktop,
	phoneLayout,
	test as base
} from './fixtures.ts';
import { countGeneral } from './limits.ts';
import { newPassword, newUsername } from './flow.ts';
import { ask, freshInstance, signedIn } from './totp-flow.ts';

/**
 * The page for finding fuel stations. The install of these tests has no station data (it comes with a release): what `/map`, the
 * stations and the tiles answer is made up here; the vehicle, its stops, the own stations and the switch are the server's. What
 * the server answers has its own API tests, distances, areas and links have unit tests. One fresh database, in this order.
 */

const button = (page: Page, name: string | RegExp) =>
	page.getByRole('button', typeof name === 'string' ? { name, exact: true } : { name });
const main = (page: Page) => page.getByRole('main');
const heading = (page: Page, name: string) => page.getByRole('heading', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const entry = (page: Page) => page.getByRole('link', { name: /^Tankstellen finden/ });

const HERE = { lat: '30.001234', lon: '40.001234' };
const DORFPUMPE = { name: 'Dorfpumpe', lat: '30.0101', lon: '40.0101' };
const FAR = { name: 'Seetank', lat: '31.5', lon: '41.5' };
const STATIONS = [
	{
		osm_id: 'node/1',
		name: 'Alpha Fuel',
		street: 'Hauptstrasse 12',
		postcode: '1234',
		town: 'Musterwil',
		lat: '30.0013',
		lon: '40.0013'
	},
	{ osm_id: 'node/2', name: null, nearby: 'Tannwies', lat: '30.02', lon: '40.02' },
	{ osm_id: 'node/3', name: 'Gamma Tank', town: 'Musterwil', lat: '30.03', lon: '40.03' },
	{ osm_id: 'node/4', name: 'Delta', town: 'Musterwil', lat: '30.04', lon: '40.04' },
	{ osm_id: 'node/5', name: 'Epsilon', town: 'Musterwil', lat: '30.05', lon: '40.05' }
];

/** What the server would say with data. Returns the addresses it was asked at. */
async function withStations(
	page: Page,
	{
		tiles = false,
		more = false,
		stations = STATIONS,
		motorway
	}: {
		tiles?: boolean;
		more?: boolean;
		stations?: typeof STATIONS;
		/** The stations on the motorway and off it; left out: the data does not say, like that of an older server. */
		motorway?: { on: string[]; off: string[] };
	} = {}
): Promise<URL[]> {
	const asked: URL[] = [];
	const mark = (id: string) =>
		motorway?.on.includes(id) ? 'on' : motorway?.off.includes(id) ? 'off' : null;
	const found = stations.map((one) => ({
		country: 'CH',
		own: null,
		motorway: mark(one.osm_id),
		...one
	}));
	const wanted = (url: URL, one: (typeof found)[number]) =>
		[null, one.motorway].includes(url.searchParams.get('motorway'));
	await page.route(/\/api\/v1\/map$/, (route) =>
		route.fulfill({
			json: {
				picture: tiles ? 'own' : 'none',
				tiles: tiles
					? { kind: 'vector', url: '/api/v1/map/{z}/{x}/{y}', max_zoom: 13, countries: ['CH'] }
					: null,
				stations: { date: '2026-12-01', stations: 5, ...(motorway && { motorway: true }) }
			}
		})
	);
	await page.route(/\/api\/v1\/map\/\d+\/\d+\/\d+$/, (route) => route.fulfill({ status: 204 }));
	await page.route(/\/map-stations\?/, (route) => {
		const url = new URL(route.request().url());
		asked.push(url);
		const side = (name: string) => Number(url.searchParams.get(name));
		return route.fulfill({
			json: {
				more,
				stations: found.filter(
					(one) =>
						wanted(url, one) &&
						Number(one.lat) >= side('south') &&
						Number(one.lat) <= side('north') &&
						Number(one.lon) >= side('west') &&
						Number(one.lon) <= side('east')
				)
			}
		});
	});
	await page.route(/\/map-stations\/search\?/, (route) => {
		const url = new URL(route.request().url());
		asked.push(url);
		const text = (url.searchParams.get('q') ?? '').toLowerCase();
		return route.fulfill({
			json: {
				places: 'tannwies'.startsWith(text)
					? [{ name: 'Tannwies', kind: 'village', country: 'CH', lat: '30.02', lon: '40.02' }]
					: [],
				stations: found.filter((one) => wanted(url, one) && one.name?.toLowerCase().includes(text))
			}
		});
	});
	return asked;
}

/** What the page gets when it asks for the location, and how often it asked. */
async function location(page: Page, gives: 'refusal' | typeof HERE) {
	await page.addInitScript((given) => {
		const counter = window as unknown as { asked: number };
		counter.asked = 0;
		navigator.geolocation.getCurrentPosition = (done, failed) => {
			counter.asked += 1;
			if (given === 'refusal') failed?.({ code: 1, PERMISSION_DENIED: 1, TIMEOUT: 3 } as never);
			else
				done({
					coords: { latitude: Number(given.lat), longitude: Number(given.lon), accuracy: 5 }
				} as never);
		};
	}, gives);
	return () => page.evaluate(() => (window as unknown as { asked: number }).asked);
}

const canDraw = (page: Page) =>
	page.evaluate(() => document.createElement('canvas').getContext('webgl2') !== null);

const test = base.extend<{ fresh: boolean; ready: void }>({
	/** Nobody is there yet: the first test makes the account. */
	fresh: [false, { option: true }],
	// The others sign in on their own: ten at once are allowed.
	ready: [
		async ({ page, fresh }, use) => {
			countGeneral(page.context());
			if (!fresh) await signedIn(page, newUsername, newPassword);
			await use();
		},
		{ auto: true }
	]
});

test.describe('on a fresh install', () => {
	test.use({ fresh: true });

	test('off until an admin switches it on: no entry, and the address leads back', async ({
		page
	}) => {
		await freshInstance(page);
		const { id } = await ask(page.context(), '/vehicles', {
			name: 'Kombi',
			fuel_type: 'petrol',
			currency: 'CHF'
		});
		for (const [day, station, total] of [
			['01', DORFPUMPE, '70.00'],
			['05', DORFPUMPE, '69.60'],
			['03', FAR, '72.00']
		] as const)
			await ask(page.context(), `/vehicles/${id}/fuel-stops`, {
				occurred_at: `2026-10-${day}T10:00:00+02:00`,
				odometer_km: null,
				volume_l: '40',
				price_entry: 'total',
				pump_total: total,
				station_name: station.name,
				station_lat: station.lat,
				station_lon: station.lon
			});

		await page.goto('/');
		await expect(page.getByRole('link', { name: /^Spritpreise in der Nähe/ })).toBeVisible();
		await expect(entry(page)).toHaveCount(0);
		await page.goto('/stations');
		await expect(page).toHaveURL(/\/more$/);
		await expect(entry(page)).toHaveCount(0);

		await page.goto('/admin/features');
		const toggle = page.getByRole('switch', { name: 'Seite „Tankstellen“', exact: true });
		await expect(toggle).toBeEnabled();
		await expect(toggle).not.toBeChecked();
		await expect(main(page).getByText(/auf etwa 1 km gerundet/)).toBeVisible();
		await toggle.click();
		await expect(main(page).getByText('Gespeichert.', { exact: true })).toBeVisible();
		await checkPage(page);

		await page.goto('/more');
		await expect(entry(page)).toBeVisible();
		// On the dashboard before the prices.
		await page.goto('/');
		await expect(entry(page)).toBeVisible();
		const rows = main(page).getByRole('link', {
			name: /Tankstellen finden|Spritpreise in der Nähe/
		});
		await expect(rows).toHaveText([/Tankstellen finden/, /Spritpreise/]);
		await location(page, 'refusal');
		await withStations(page);
		await entry(page).click();
		await expect(heading(page, 'Tankstellen')).toBeVisible();
		await button(page, 'Mehr').click();
		await expect(heading(page, 'Übersicht')).toBeVisible();
	});
});

test('the list: own first, the server gets a rounded point, and a station leads to the map app and the form', async ({
	page
}) => {
	await phoneLayout(page);
	await location(page, HERE);
	const asked = await withStations(page);
	await page.goto('/stations');
	await expect(button(page, /^Dorfpumpe 1[.,]740 CHF\/L am .* 1[.,]3 km$/)).toHaveCount(2);
	await expect(button(page, /^Alpha Fuel Hauptstrasse 12, 1234 Musterwil 10 m$/)).toBeVisible();
	await expect(button(page, /^Tankstelle Tannwies bei Tannwies 2[.,]8 km$/)).toBeVisible();
	await expect(button(page, /^Seetank/)).toHaveCount(0);
	await expect(page.getByRole('radio', { name: 'Karte', exact: true })).toHaveCount(0);
	await checkPage(page);

	// Never the exact location: its middle is a point with two decimals.
	const [first] = asked;
	const middle = (a: string, b: string) =>
		(Number(first.searchParams.get(a)) + Number(first.searchParams.get(b))) / 2;
	expect(middle('south', 'north')).toBeCloseTo(30, 5);
	expect(middle('west', 'east')).toBeCloseTo(40, 5);

	const onlyOwn = page.getByRole('checkbox', { name: 'Nur meine', exact: true });
	await onlyOwn.check({ force: true });
	await expect(button(page, /^Seetank/)).toBeVisible();
	await expect(button(page, /^Alpha Fuel/)).toHaveCount(0);
	await onlyOwn.uncheck({ force: true });

	// One that is not close: the route comes first, and asks once for the app.
	const row = button(page, /^Dorfpumpe/).first();
	await row.click();
	const sheet = page.getByRole('dialog', { name: 'Dorfpumpe', exact: true });
	await expect(sheet.getByText('2-mal', { exact: true })).toBeVisible();
	await expect(sheet.getByText(/^1[.,]740 CHF\/L$/)).toBeVisible();
	await checkPage(page);
	await button(page, 'Route öffnen').click();
	const apps = page.getByRole('dialog', { name: 'Route öffnen mit', exact: true });
	const google = apps.getByRole('link', { name: /^Google Maps/ });
	await expect(google).toHaveAttribute(
		'href',
		'https://www.google.com/maps/dir/?api=1&destination=30.0101%2C40.0101&travelmode=driving'
	);
	await expect(google).toHaveAttribute('rel', 'noopener noreferrer');
	await checkPage(page);
	const sent: (string | undefined)[] = [];
	await page.context().route('https://www.google.com/**', (route) => {
		sent.push(route.request().headers().referer);
		return route.fulfill({ contentType: 'text/html', body: '<title>stub</title>' });
	});
	const opened = page.context().waitForEvent('page');
	await google.click();
	await (await opened).close();
	expect(sent).toEqual([undefined]);
	await expect(apps).toHaveCount(0);
	await expect(sheet.getByRole('link', { name: /^Route öffnen/ })).toBeVisible();
	await page.goBack();
	await expect(sheet).toHaveCount(0);
	await expect(row).toBeFocused();

	// Here one stands: the stop comes first, and the form has the station with its ID.
	await button(page, /^Alpha Fuel/).click();
	await expect(page.getByText('Du bist hier', { exact: true })).toBeVisible();
	await expect(page.getByText('Mit Kombi wurde hier noch nie getankt.')).toBeVisible();
	await button(page, 'Tankstopp hier erfassen').click();
	await expect(field(page, 'Tankstelle')).toHaveValue('Alpha Fuel');
	// Nothing is typed yet: closing asks nothing, and the station is there again.
	await button(page, 'Abbrechen').click();
	await expect(field(page, 'Tankstelle')).toHaveCount(0);
	await button(page, 'Tankstopp hier erfassen').click();
	await field(page, 'Liter').fill('40');
	await field(page, 'Bezahlter Preis').fill('80');
	await field(page, 'Kilometerstand').fill('1000');
	await page.locator('.footer button[type=submit]').click();
	await expect(heading(page, 'Übersicht')).toBeVisible();
	const [{ id }] = await ask(page.context(), '/vehicles', undefined, 'GET');
	const { stops } = await ask(page.context(), `/vehicles/${id}/fuel-stops`, undefined, 'GET');
	expect(stops[0]).toMatchObject({
		station_name: 'Alpha Fuel',
		station_lat: '30.0013',
		station_osm_id: 'node/1'
	});

	// Nothing of where one was or what was looked at stays on the device.
	const kept = await page.evaluate(() => JSON.stringify({ ...localStorage }));
	expect(kept).not.toContain('30.00');
	expect(kept).not.toContain('Dorfpumpe');
	// Back on the page nothing is open, and "Back" leaves it at once.
	await page.goBack();
	await expect(heading(page, 'Tankstellen')).toBeVisible();
	await expect(page.locator('dialog[open]')).toHaveCount(0);
});

test('without a location: own by visits, a search moves the point, and it is asked for only on a tap', async ({
	page
}) => {
	await phoneLayout(page);
	const times = await location(page, 'refusal');
	const asked = await withStations(page);
	await page.goto('/stations');
	await expect(heading(page, 'Ohne Standort')).toBeVisible();
	await expect(button(page, /^Dorfpumpe 2-mal besucht, .* · 1[.,]740 CHF\/L$/)).toBeVisible();
	expect(asked).toEqual([]);
	await checkPage(page);
	expect(await times()).toBe(1);
	await page.reload();
	await expect(heading(page, 'Ohne Standort')).toBeVisible();
	expect(await times()).toBe(0);
	await button(page, 'Mein Standort').click();
	await expect(main(page).getByText(/^Der Browser gibt den Standort nicht frei/)).toBeVisible();

	await page.getByRole('searchbox', { name: 'Ort oder Tankstelle' }).fill('tann');
	await button(page, /^Tannwies/).click();
	await expect(heading(page, 'Deine bei Tannwies')).toBeVisible();
	await expect(button(page, /^Gamma Tank Musterwil 1[.,]5 km$/)).toBeVisible();
	await checkPage(page);

	// Small windows and very large text.
	await page.setViewportSize({ width: 320, height: 568 });
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
		document.documentElement.dataset.theme = 'dark';
	});
	await expectNoOverflow(page, 'the list');
	await button(page, /^Gamma Tank/).click();
	await expect(page.getByRole('dialog', { name: 'Gamma Tank', exact: true })).toBeVisible();
	await expectNoOverflow(page, 'a station');
	await checkPage(page);
});

test('where the data has no stations, the map app is one tap away', async ({ page }) => {
	await phoneLayout(page);
	await location(page, HERE);
	const asked = await withStations(page, { stations: [] });
	await page.goto('/stations');
	await expect(heading(page, 'Hier kennt Gefuel keine Tankstellen')).toBeVisible();
	// Three times, each further out, and no more.
	expect(asked).toHaveLength(3);
	await expect(page.getByRole('link', { name: /^In der Karten-App suchen/ })).toHaveAttribute(
		'href',
		/[?&]q(uery)?=Tankstelle$/
	);
	await expect(button(page, /^Dorfpumpe/).first()).toBeVisible();
});

test('on the motorway or off it: list and search, remembered, and only offered when the data says it', async ({
	page
}) => {
	const choice = (name: string) => page.getByRole('radio', { name, exact: true });
	await location(page, HERE);
	// An older server: no choice, and nothing it would refuse, though the device remembers one.
	await page.addInitScript(() => (localStorage['gefuel.finder-motorway'] ??= 'on'));
	const before = await withStations(page);
	await page.goto('/stations');
	await expect(button(page, /^Gamma Tank/)).toBeVisible();
	await expect(choice('An der Autobahn')).toHaveCount(0);
	expect(before.some((url) => url.searchParams.has('motorway'))).toBe(false);
	await page.unrouteAll({ behavior: 'ignoreErrors' });

	const asked = await withStations(page, {
		motorway: { on: ['node/1'], off: ['node/3', 'node/4', 'node/5'] }
	});
	await page.reload();
	await expect(choice('An der Autobahn')).toBeChecked();
	await expect(button(page, /^Alpha Fuel/).first()).toBeVisible();
	await expect(button(page, /^Gamma Tank/)).toHaveCount(0);
	// Typed by hand: nobody knows where it lies.
	await expect(button(page, /^Dorfpumpe/)).toHaveCount(0);
	expect(asked.every((url) => url.searchParams.get('motorway') === 'on')).toBe(true);
	await checkPage(page);
	await button(page, /^Alpha Fuel/)
		.first()
		.click();
	const mark = page.locator('.where').getByText('An der Autobahn', { exact: true });
	await expect(mark).toBeVisible();
	await checkPage(page);
	await page.goBack();
	await expect(mark).toHaveCount(0);

	await choice('Abseits').check({ force: true });
	await expect(button(page, /^Gamma Tank/)).toBeVisible();
	await expect(button(page, /^Alpha Fuel/)).toHaveCount(0);
	// One nobody can place is only among all.
	await expect(button(page, /^Tankstelle Tannwies/)).toHaveCount(0);
	await page.getByRole('searchbox', { name: 'Ort oder Tankstelle' }).fill('alpha');
	await expect(heading(page, 'Keine passende Tankstelle')).toBeVisible();
	await checkPage(page);
	await button(page, 'Alle zeigen').click();
	await expect(button(page, /^Alpha Fuel/).first()).toBeVisible();
	await page.getByRole('searchbox', { name: 'Ort oder Tankstelle' }).fill('');
	await expect(button(page, /^Tankstelle Tannwies/)).toBeVisible();
	await page.reload();
	await expect(choice('Alle')).toBeChecked();

	// The map shows the same, and says when it has nothing to show.
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	await withStations(page, { tiles: true, motorway: { on: [], off: ['node/1'] } });
	await page.reload();
	if (!(await canDraw(page))) return;
	if (!isDesktop(page)) await choice('Karte').check({ force: true });
	await expect(page.locator('canvas')).toBeVisible();
	const none = main(page).getByText('Im Ausschnitt ist keine an der Autobahn bekannt.');
	await expect(none).toHaveCount(0);
	await choice('An der Autobahn').check({ force: true });
	await expect(none).toBeVisible();
	await checkPage(page);
	await choice('Abseits').check({ force: true });
	await expect(none).toHaveCount(0);

	// The data comes while the page is open: then the map asks again, too, and not only the list.
	// Another page first: this one's map may still be about to ask, and that would count as a question of the new one.
	await page.goto('/more');
	await page.unrouteAll({ behavior: 'ignoreErrors' });
	const all = STATIONS.map(({ osm_id }) => osm_id);
	const late = await withStations(page, {
		tiles: true,
		more: true,
		motorway: { on: [], off: all }
	});
	const empty = /\/api\/v1\/map$/;
	await page.route(empty, async (route) => {
		const answer = { picture: 'own', stations: null };
		const tiles = { kind: 'vector', url: '/api/v1/map/{z}/{x}/{y}', max_zoom: 13, countries: [] };
		await route.fulfill({ json: { ...answer, tiles } });
	});
	await page.goto('/stations');
	await expect(main(page).getByText(/auf diesem Server noch nicht geladen/)).toBeVisible();
	await expect(page.locator('canvas')).toBeVisible();
	await expect(button(page, 'Näher heran')).toBeVisible();
	expect(late).toEqual([]);
	await page.unroute(empty);
	await withStations(page, { tiles: true, more: true, motorway: { on: [], off: all } }).then(
		async (again) => {
			await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
			// Five are enough for the list, so the second question is the map's.
			await expect.poll(() => again.length).toBeGreaterThan(1);
			expect(again.every((url) => url.searchParams.get('motorway') === 'off')).toBe(true);
		}
	);
});

test('without a connection: the own stations with their distances', async ({ page, guard }) => {
	await phoneLayout(page);
	guard.allowFailedLoad(/^\/api\/v1\//);
	await location(page, HERE);
	await withStations(page);
	await page.goto('/more');
	// The device keeps its copy of the stations while the app is used.
	const [{ id }] = await ask(page.context(), '/vehicles', undefined, 'GET');
	await expect
		.poll(() =>
			page.evaluate(
				(key) =>
					new Promise<boolean>((done) => {
						const open = indexedDB.open('gefuel');
						open.onsuccess = () => {
							const get = open.result.transaction('cache').objectStore('cache').getKey(key);
							get.onsuccess = () => {
								open.result.close();
								done(get.result === key);
							};
						};
					}),
				`stations:${id}`
			)
		)
		.toBe(true);
	await page.route(/\/api\/v1\//, (route) => route.abort());
	await entry(page).click();
	await expect(main(page).getByText(/^Keine Verbindung\. Du siehst nur/)).toBeVisible();
	await expect(button(page, /^Dorfpumpe .* 1[.,]3 km$/)).toBeVisible();
	await expect(page.getByRole('searchbox')).toHaveCount(0);
	await button(page, /^Dorfpumpe/).click();
	await expect(button(page, 'Route öffnen')).toBeVisible();
	await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('the map on the phone: the same stations, remembered as the last view', async ({ page }) => {
	await phoneLayout(page);
	// Off the rounded place by as much as shows in the areas below.
	await location(page, { lat: '30.004', lon: '40.004' });
	// More than the list got: so the map asks for what it shows.
	const asked = await withStations(page, { tiles: true, more: true });
	await page.goto('/stations');
	test.skip(!(await canDraw(page)), 'this browser cannot draw the map');
	await expect(button(page, /^Alpha Fuel/).first()).toBeVisible();
	await page.getByRole('radio', { name: 'Karte', exact: true }).check({ force: true });
	const canvas = page.locator('canvas');
	await expect(canvas).toBeVisible();
	await expect(button(page, /^Alpha Fuel/)).toHaveCount(0);
	await checkPage(page);
	// The rounded location is in the middle, and next to it the station: its pin stands above that.
	const box = await canvas.boundingBox();
	if (!box) throw new Error('no map');
	await expect(async () => {
		await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2 - 14);
		await expect(page.getByRole('dialog', { name: 'Alpha Fuel', exact: true })).toBeVisible({
			timeout: 1000
		});
	}).toPass();
	await page.goBack();
	await expect(page.locator('dialog[open]')).toHaveCount(0);
	await expect.poll(() => asked.length).toBeGreaterThan(1);
	const before = asked.length;
	await button(page, 'Näher heran').click();
	await expect.poll(() => asked.length).toBeGreaterThan(before);
	// However near the map is: the server is asked for whole hundredths of a degree, around the rounded location.
	for (const url of asked.slice(1)) {
		const [, west, , east] = ['south', 'west', 'north', 'east'].map((side) => {
			expect(url.searchParams.get(side)).toMatch(/^-?\d+(\.\d{1,2})?$/);
			return Number(url.searchParams.get(side));
		});
		expect((west + east) / 2).toBeCloseTo(40, 5);
	}
	await page.reload();
	await expect(page.getByRole('radio', { name: 'Karte', exact: true })).toBeChecked();
	await expect(canvas).toBeVisible();
	await page.getByRole('radio', { name: 'Liste', exact: true }).check({ force: true });
	await expect(canvas).toHaveCount(0);
});

test('the desktop: list and map side by side, a station lies on the map', async ({ page }) => {
	test.skip(!isDesktop(page), 'the phones do not have this layout');
	await location(page, HERE);
	await withStations(page, { tiles: true });
	await page.goto('/stations');
	await expect(page.locator('canvas')).toBeVisible();
	const row = button(page, /^Dorfpumpe/).first();
	await expect(row).toBeVisible();
	await expect(page.getByRole('radio', { name: 'Karte', exact: true })).toHaveCount(0);
	await row.click();
	const panel = page.getByRole('group', { name: 'Dorfpumpe', exact: true });
	await expect(panel.getByRole('heading', { name: 'Dorfpumpe', exact: true })).toBeFocused();
	await expect(page.locator('dialog[open]')).toHaveCount(0);
	await checkPage(page);
	// The next one takes its place; one step back closes it.
	await button(page, /^Gamma Tank/).click();
	await expect(page.getByRole('group', { name: 'Gamma Tank', exact: true })).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(page.getByRole('group', { name: 'Gamma Tank', exact: true })).toHaveCount(0);
	await expect(button(page, /^Gamma Tank/)).toBeFocused();

	// Beside the open form another station takes the place of the one in it.
	await row.click();
	await button(page, 'Tankstopp hier erfassen').click();
	await expect(field(page, 'Tankstelle')).toHaveValue('Dorfpumpe');
	await button(page, /^Gamma Tank/).click();
	await button(page, 'Tankstopp hier erfassen').click();
	await expect(field(page, 'Tankstelle')).toHaveValue('Gamma Tank');
});
