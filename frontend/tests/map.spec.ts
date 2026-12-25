import type { BrowserContext, Page, Route } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, phoneLayout, test } from './fixtures.ts';
import { countGeneral, sessionFresh, sessionTight } from './limits.ts';
import { newPassword, newUsername } from './flow.ts';
import { expectHome, firstRunToTotpStep, signOut, useSession } from './totp-flow.ts';

/**
 * Finding a station on the map and in its list, and the map's settings. The install of these tests has no station data and
 * no maps (they come with a release, or from the internet): what `/map`, the stations and the tiles answer is made up here,
 * the vehicle, its stops and the settings are the server's. What the server answers has its own API tests. The tests run in
 * this order on one fresh database.
 */

type Cookies = Awaited<ReturnType<BrowserContext['cookies']>>;
let session: Cookies = [];
let kombi = '';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) =>
	page
		.getByLabel(name, { exact: true })
		.and(page.locator('input:not([type=radio]), select, textarea'));
const station = (page: Page) => field(page, 'Tankstelle');
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Tankstelle suchen', exact: true });
const inDialog = (page: Page, name: string | RegExp) =>
	dialog(page).getByRole('button', typeof name === 'string' ? { name, exact: true } : { name });
const tab = (page: Page, name: 'Karte' | 'Liste') =>
	dialog(page).getByRole('radio', { name, exact: true });

/** Calls the API as the signed-in user. */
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

const HOME = { lat: '30.001', lon: '40.001' };
const STATIONS = [
	{
		osm_id: 'node/1',
		name: 'Alpha Fuel',
		street: 'Hauptstrasse 12',
		postcode: '1234',
		town: 'Musterwil',
		lat: '30.01',
		lon: '40.01'
	},
	{ osm_id: 'node/2', name: null, nearby: 'Tannwies', lat: '30.02', lon: '40.02' },
	/** Beside the vehicle's own "Dorfpumpe". */
	{ osm_id: 'way/3', name: 'Gamma Tank', town: 'Musterwil', lat: '30.0012', lon: '40.001' }
];
const DORFPUMPE = { name: 'Dorfpumpe', ...HOME };

type Known = Record<string, { same: boolean; name: string; lat: string; lon: string }>;
const BESIDE: Known = { 'way/3': { same: false, ...DORFPUMPE } };
const KNOWN: Known = {
	...BESIDE,
	'node/1': { same: true, name: 'Meine Alpha', lat: '30.01', lon: '40.01' }
};

const answer = (route: Route, json: unknown) => route.fulfill({ json });

/** What the server would say with data. The first test makes "Meine Alpha" a station of the vehicle. */
async function withStations(
	page: Page,
	{ tiles = false, known = KNOWN }: { tiles?: boolean; known?: Known } = {}
): Promise<string[]> {
	const asked: string[] = [];
	const found = STATIONS.map((one) => ({
		country: 'CH',
		...one,
		own: known[one.osm_id]
			? {
					same: known[one.osm_id].same,
					station: {
						name: known[one.osm_id].name,
						lat: known[one.osm_id].lat,
						lon: known[one.osm_id].lon,
						osm_id: known[one.osm_id].same ? one.osm_id : null,
						visits: 1,
						last_visit: '2026-10-01'
					}
				}
			: null
	}));
	await page.route(/\/api\/v1\/map$/, (route) =>
		answer(route, {
			picture: tiles ? 'own' : 'none',
			tiles: tiles
				? { kind: 'vector', url: '/api/v1/map/{z}/{x}/{y}', max_zoom: 13, countries: ['CH'] }
				: null,
			stations: { date: '2026-12-01', stations: 3 }
		})
	);
	await page.route(/\/api\/v1\/map\/\d+\/\d+\/\d+$/, (route) => {
		asked.push(new URL(route.request().url()).pathname);
		return route.fulfill({ status: 204 });
	});
	await page.route(/\/map-stations\?/, (route) => {
		const area = new URL(route.request().url()).searchParams;
		const [south, west, north, east] = ['south', 'west', 'north', 'east'].map((side) =>
			Number(area.get(side))
		);
		return answer(route, {
			more: false,
			stations: found.filter(
				({ lat, lon }) =>
					Number(lat) >= south && Number(lat) <= north && Number(lon) >= west && Number(lon) <= east
			)
		});
	});
	await page.route(/\/map-stations\/search\?/, (route) => {
		const text = (new URL(route.request().url()).searchParams.get('q') ?? '').toLowerCase();
		return answer(route, {
			places: 'tannwies'.startsWith(text)
				? [{ name: 'Tannwies', kind: 'village', country: 'CH', lat: '30.02', lon: '40.02' }]
				: [],
			stations: found.filter(({ name }) => name?.toLowerCase().includes(text))
		});
	});
	return asked;
}

async function start(page: Page, path = '/add'): Promise<void> {
	if (session.length === 0 || sessionTight()) {
		await page.goto('/login');
		const login = { username: newUsername, password: newPassword };
		expect((await call(page, 'POST', '/auth/login', login)).status).toBe(200);
		session = await page.context().cookies();
		sessionFresh();
		kombi = (await call(page, 'GET', '/vehicles')).json[0].id;
	}
	countGeneral(page.context());
	await useSession(page, session);
	await page.goto(path);
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
}

async function openMap(page: Page, name = 'Weitere Tankstellen suchen'): Promise<void> {
	await station(page).click();
	await button(page, name).click();
	await expect(dialog(page)).toBeVisible();
}

const draftValues = (page: Page) =>
	page.evaluate(() => {
		const key = Object.keys(localStorage).find((name) => name.includes('stop-draft'));
		return key ? JSON.parse(localStorage.getItem(key) ?? 'null').values : null;
	});

/** How often the page asks for the location, and what it gets. */
async function location(page: Page, gives: 'nothing' | 'refusal' | typeof HOME) {
	await page.addInitScript((given) => {
		const counter = window as unknown as { asked: number };
		counter.asked = 0;
		navigator.geolocation.getCurrentPosition = (done, failed) => {
			counter.asked += 1;
			if (given === 'nothing') return;
			if (given === 'refusal') failed?.({ code: 1, PERMISSION_DENIED: 1, TIMEOUT: 3 } as never);
			else
				done({
					coords: { latitude: Number(given.lat), longitude: Number(given.lon), accuracy: 5 }
				} as never);
		};
	}, gives);
	return () => page.evaluate(() => (window as unknown as { asked: number }).asked);
}

/** The map's picture is drawn with WebGL2, which not every browser of the tests has. */
const canDraw = (page: Page) =>
	page.evaluate(() => document.createElement('canvas').getContext('webgl2') !== null);

test('without data there is no button; a station of the list goes into the form and the stop', async ({
	page
}) => {
	countGeneral(page.context());
	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, 'Überspringen').click();
	await expectHome(page);
	kombi = (
		await call(page, 'POST', '/vehicles', { name: 'Kombi', fuel_type: 'petrol', currency: 'CHF' })
	).json.id;
	expect((await call(page, 'PATCH', '/me', { default_vehicle_id: kombi })).status).toBe(200);
	expect(
		(
			await call(page, 'POST', `/vehicles/${kombi}/fuel-stops`, {
				id: '01920000-0000-7000-8000-000000000001',
				occurred_at: '2026-10-01T10:00:00+02:00',
				odometer_km: null,
				volume_l: '40',
				price_entry: 'total',
				pump_total: '80.00',
				station_name: DORFPUMPE.name,
				station_lat: DORFPUMPE.lat,
				station_lon: DORFPUMPE.lon
			})
		).status
	).toBe(201);
	session = await page.context().cookies();

	const info = page.waitForResponse(/\/api\/v1\/map$/);
	await page.goto('/add');
	await station(page).click();
	await info;
	await expect(page.getByRole('listbox').getByRole('option')).toHaveCount(1);
	await expect(button(page, 'Weitere Tankstellen suchen')).toHaveCount(0);
	await expect(button(page, 'Auf der Karte suchen')).toHaveCount(0);

	// With stations and no picture: the list alone, about the vehicle's last station.
	await location(page, 'refusal');
	await withStations(page, { known: BESIDE });
	await page.goto('/add');
	await openMap(page);
	await expect(tab(page, 'Karte')).toHaveCount(0);
	await expect(inDialog(page, /^Dorfpumpe/)).toBeVisible();
	await expect(inDialog(page, /^Alpha Fuel Hauptstrasse 12, 1234 Musterwil$/)).toBeVisible();
	await expect(inDialog(page, /^Tankstelle Tannwies bei Tannwies$/)).toBeVisible();
	// The one beside the own station is not a second entry.
	await expect(inDialog(page, /^Gamma Tank/)).toHaveCount(0);
	const credit = dialog(page).getByRole('link', { name: /^© OpenStreetMap-Mitwirkende/ });
	await expect(credit).toHaveAttribute('href', 'https://www.openstreetmap.org/copyright');
	await checkPage(page);

	await inDialog(page, /^Alpha Fuel/).click();
	await expect(dialog(page).getByRole('heading', { name: 'Alpha Fuel' })).toBeFocused();
	await checkPage(page);
	// Under a name of one's own.
	await inDialog(page, 'Eigener Name').click();
	await field(page, 'So heißt sie bei dir').fill('Meine Alpha');
	await inDialog(page, 'Übernehmen').click();
	await expect(dialog(page)).toHaveCount(0);
	await expect(station(page)).toHaveValue('Meine Alpha');
	await expect(station(page)).toBeFocused();
	const picked = {
		station_name: 'Meine Alpha',
		station_lat: '30.01',
		station_lon: '40.01',
		station_osm_id: 'node/1'
	};
	await expect.poll(() => draftValues(page)).toMatchObject(picked);

	// The draft keeps it over a reload, and the stop gets it.
	await page.reload();
	await expect(station(page)).toHaveValue('Meine Alpha');
	await field(page, 'Liter').fill('40');
	await field(page, 'Bezahlter Preis').fill('80');
	await field(page, 'Kilometerstand').fill('1000');
	await page.locator('.footer button[type=submit]').click();
	await expectHome(page);
	const stops = (await call(page, 'GET', `/vehicles/${kombi}/fuel-stops`)).json.stops;
	expect(stops[0]).toMatchObject(picked);
});

test('search by place and name; the own name stays, and the name of the map is one tap away', async ({
	page
}) => {
	await location(page, HOME);
	await withStations(page);
	await start(page);
	await openMap(page);
	// With a location every station has its distance.
	await expect(inDialog(page, /^Tankstelle Tannwies .*2[.,]8 km$/)).toBeVisible();

	const search = dialog(page).getByRole('searchbox', { name: 'Ort oder Tankstelle' });
	await search.fill('tann');
	await inDialog(page, /^Tannwies/).click();
	await expect(search).toHaveValue('');
	await expect(
		dialog(page).getByRole('heading', { name: 'Tankstellen bei Tannwies' })
	).toBeVisible();

	await search.fill('alpha');
	await inDialog(page, /^Meine Alpha/).click();
	await expect(dialog(page).getByText('In der Karte: Alpha Fuel')).toBeVisible();
	await inDialog(page, 'Umbenennen').click();
	const name = field(page, 'So heißt sie bei dir');
	await expect(name).toHaveValue('Meine Alpha');
	await checkPage(page);
	await inDialog(page, 'Namen der Karte verwenden: Alpha Fuel').click();
	await expect(name).toHaveValue('Alpha Fuel');
	// Escape leaves the question first, then the dialog; the form is still there.
	await page.keyboard.press('Escape');
	await expect(name).toHaveCount(0);
	await expect(dialog(page)).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(dialog(page)).toHaveCount(0);
	await expect(station(page)).toHaveValue('');
	await expect(station(page)).toBeFocused();
});

test('an old own station beside one of the map: the user says whether it is the same', async ({
	page
}) => {
	await location(page, 'refusal');
	await withStations(page);
	await start(page);
	for (const [choice, expected] of [
		[/^Dorfpumpe Ja, dein Name bleibt/, 'Dorfpumpe'],
		[/^Gamma Tank Nein, eine andere/, 'Gamma Tank']
	] as const) {
		await openMap(page);
		await inDialog(page, /^Dorfpumpe/).click();
		await expect(dialog(page).getByRole('heading', { name: 'Meinst du diese?' })).toBeFocused();
		await inDialog(page, choice).click();
		await expect(station(page)).toHaveValue(expected);
		await expect.poll(() => draftValues(page)).toMatchObject({ station_osm_id: 'way/3' });
	}
	// Another name typed afterwards is another station.
	await station(page).fill('Beta');
	await expect
		.poll(() => draftValues(page))
		.toMatchObject({ station_name: 'Beta', station_lat: '', station_osm_id: '' });
	await station(page).fill('');
});

test('the location is asked for once: refused or not answered, only a tap asks again', async ({
	page
}) => {
	const asked = await location(page, 'nothing');
	await withStations(page);
	await start(page);
	await openMap(page);
	await expect(inDialog(page, /^Meine Alpha/)).toBeVisible();
	expect(await asked()).toBe(1);
	await inDialog(page, 'Schließen').click();
	await page.reload();
	await openMap(page);
	await expect(inDialog(page, /^Meine Alpha Hauptstrasse 12, 1234 Musterwil$/)).toBeVisible();
	expect(await asked()).toBe(0);
	await inDialog(page, 'Mein Standort').click();
	expect(await asked()).toBe(1);
	// "Back" closes the map and leaves the form.
	await page.goBack();
	await expect(dialog(page)).toHaveCount(0);
	await expect(station(page)).toBeVisible();
});

test('without a connection only the own stations are offered, and why', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/map$/);
	await withStations(page);
	await start(page);
	await station(page).click();
	await expect(button(page, 'Weitere Tankstellen suchen')).toBeVisible();
	await page.keyboard.press('Escape');
	await page.unroute(/\/api\/v1\/map$/);
	await page.route(/\/api\/v1\/map$/, (route) => route.abort());
	await station(page).press('ArrowDown');
	await station(page).press('Escape');
	await page.goto('/add');
	await station(page).click();
	await expect(page.getByText(/^Ohne Verbindung siehst du nur deine eigenen/)).toBeVisible();
	await expect(button(page, 'Weitere Tankstellen suchen')).toHaveCount(0);
});

test('the map: pins, an own pin with "Set here", and nothing of it left after closing', async ({
	page
}) => {
	await location(page, 'refusal');
	const tiles = await withStations(page, { tiles: true });
	await start(page);
	test.skip(!(await canDraw(page)), 'this browser cannot draw the map');
	const loaded: string[] = [];
	page.on('request', (request) => loaded.push(new URL(request.url()).pathname));
	await station(page).click();
	// The program of the map is not loaded before it is asked for.
	expect(loaded.filter((path) => path.includes('maplibre'))).toEqual([]);
	await button(page, 'Auf der Karte suchen').click();
	await expect(tab(page, 'Karte')).toBeChecked();
	const canvas = dialog(page).locator('canvas');
	await expect(canvas).toBeVisible();
	await expect.poll(() => tiles.length).toBeGreaterThan(0);
	await expect(button(page, 'Hier setzen')).toBeVisible();
	await checkPage(page);

	// It starts at the vehicle's last station. A new pin there is close to it: asked before there is a second one.
	await button(page, 'Hier setzen').click();
	await expect(dialog(page).getByText(/^Dein Pin liegt ganz nahe/)).toBeVisible();
	await inDialog(page, 'Nein, eigener Pin').click();
	await field(page, 'Name').fill('Hofladen');
	await expect(dialog(page).getByText(/sehen auch den Pin/)).toBeVisible();
	await checkPage(page);
	await field(page, 'Name').press('Enter');
	await expect(dialog(page)).toHaveCount(0);
	await expect(page.locator('canvas')).toHaveCount(0);
	await expect(station(page)).toHaveValue('Hofladen');
	const values = await draftValues(page);
	expect(values).toMatchObject({ station_name: 'Hofladen', station_osm_id: '' });
	expect(Number(values.station_lat)).toBeCloseTo(30.01, 3);

	// Again it starts there, so the station's own pin stands in the middle: a tap on it.
	await openMap(page, 'Auf der Karte suchen');
	await expect(button(page, 'Hier setzen')).toBeVisible();
	const box = await canvas.boundingBox();
	if (!box) throw new Error('no map');
	await expect(async () => {
		await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2 - 14);
		await expect(dialog(page).getByRole('heading', { name: 'Meine Alpha' })).toBeVisible({
			timeout: 1000
		});
	}).toPass();
	await inDialog(page, 'Schließen').last().click();

	// A long press (here the right button) elsewhere: no known station, the name at once.
	await page.mouse.click(box.x + 40, box.y + 60, { button: 'right' });
	await expect(dialog(page).getByRole('heading', { name: 'Eigener Pin' })).toBeVisible();
	await inDialog(page, 'Abbrechen').click();

	// The list beside it has the same.
	await tab(page, 'Liste').check({ force: true });
	await expect(inDialog(page, /^Meine Alpha/)).toBeVisible();
	await inDialog(page, 'Schließen').click();
	await expect(dialog(page)).toHaveCount(0);

	// After signing out nothing asks for the map any more, and no answer of it was kept.
	const kept = await page.evaluate(async () => {
		const names = await caches.keys();
		return { names, storage: Object.keys(localStorage).filter((key) => key.includes('map')) };
	});
	expect(kept.names).toEqual([]);
	const before = loaded.length;
	await button(page, 'Abbrechen').click();
	await button(page, 'Verwerfen').click();
	await expectHome(page);
	await signOut(page);
	session = [];
	expect(loaded.slice(before).filter((path) => path.includes('/map'))).toEqual([]);
	expect(
		await page.evaluate(() => Object.keys(localStorage).filter((key) => key.includes('gefuel.map')))
	).toEqual([]);
});

test('a device that cannot draw the map gets the list', async ({ page }) => {
	await page.addInitScript(() => {
		HTMLCanvasElement.prototype.getContext = () => null;
	});
	await location(page, 'refusal');
	await withStations(page, { tiles: true });
	await start(page);
	await openMap(page, 'Auf der Karte suchen');
	await expect(dialog(page).getByText(/^Dieses Gerät kann die Karte nicht zeichnen/)).toBeVisible();
	await expect(tab(page, 'Karte')).toHaveCount(0);
	await expect(inDialog(page, /^Meine Alpha/)).toBeVisible();
});

test('small windows, very large text and the dark theme', async ({ page }) => {
	await phoneLayout(page);
	await location(page, HOME);
	await withStations(page, { tiles: true });
	await start(page);
	await page.setViewportSize({ width: 320, height: 568 });
	await page.evaluate(() => {
		document.documentElement.style.fontSize = '200%';
		document.documentElement.dataset.theme = 'dark';
	});
	await openMap(page, 'Auf der Karte suchen');
	await expectNoOverflow(page, 'the map');
	await checkPage(page);
	await tab(page, 'Liste').check({ force: true });
	await expectNoOverflow(page, 'the list');
	await inDialog(page, /^Meine Alpha/).click();
	await expectNoOverflow(page, 'a station');
	await checkPage(page);
	const take = inDialog(page, 'Übernehmen');
	await take.scrollIntoViewIfNeeded();
	await expect(take).toBeInViewport();
});

const COUNTRY = { map: null, download: null };
const MAP = { damaged: false, bytes: 198_000_000, data_date: '2026-12-01', max_zoom: 13 };

test('the administration: the own map and the download of a country', async ({ page }) => {
	let swiss: Record<string, unknown> = { ...COUNTRY };
	const state = () => ({
		folder: 'ready',
		free_bytes: 900_000_000,
		source: 'maps.example',
		countries: [
			{ code: 'CH', estimated_bytes: 198_000_000, ...swiss },
			{ code: 'DE', estimated_bytes: 1_400_000_000, ...COUNTRY },
			{ code: 'LI', estimated_bytes: 8_000_000, map: MAP, download: null }
		]
	});
	await page.route(/\/api\/v1\/admin\/map$/, (route) => answer(route, state()));
	await page.route(/\/admin\/map\/countries\/CH/, (route) => {
		const method = route.request().method();
		const running = { state: 'running', done_bytes: 0, total_bytes: null, error: null };
		swiss = { ...COUNTRY, download: method === 'POST' ? running : null };
		return answer(route, state());
	});
	await start(page, '/admin/map');
	await expect(page.getByRole('radio', { name: 'Keine', exact: true })).toBeChecked();
	await page.getByRole('radio', { name: 'Eigene Karte', exact: true }).check();
	await button(page, 'Karte speichern').click();
	await expect(page.getByText('Karte gespeichert.', { exact: true })).toBeVisible();

	const row = (name: string) =>
		page.getByRole('main').getByRole('listitem').filter({ hasText: name });
	await expect(row('Liechtenstein')).toContainText('198 MB, Stand');
	await page.getByText('Weitere Länder', { exact: true }).click();
	await expect(row('Deutschland')).toContainText(
		'Zu wenig Platz: braucht 1.4 GB, frei sind 400 MB.'
	);
	await checkPage(page);
	await button(page, 'Laden: Schweiz').click();
	await expect(row('Schweiz')).toContainText('Der Download beginnt');
	// The page asks by itself how far it is.
	swiss = {
		...COUNTRY,
		download: { state: 'running', done_bytes: 99, total_bytes: 198, error: null }
	};
	await expect(row('Schweiz').getByRole('progressbar')).toHaveAttribute('value', '50');
	swiss = {
		...COUNTRY,
		download: { state: 'failed', done_bytes: 0, total_bytes: null, error: 'source_unavailable' }
	};
	await expect(row('Schweiz')).toContainText('Die Quelle ist nicht erreichbar');
	await button(page, 'Erneut versuchen: Schweiz').click();
	await button(page, 'Abbrechen: Schweiz').click();
	await expect(button(page, 'Laden: Schweiz')).toBeVisible();

	// A folder that is missing is explained, and nothing is offered that cannot work.
	await page.unroute(/\/api\/v1\/admin\/map$/);
	await page.route(/\/api\/v1\/admin\/map$/, (route) =>
		answer(route, { ...state(), folder: 'missing', free_bytes: null })
	);
	await page.reload();
	await expect(page.getByText(/^Es gibt keinen Ordner für Karten/)).toBeVisible();
	await expect(button(page, 'Entfernen: Liechtenstein')).toHaveCount(0);
});

test('the live map: said before, asked for only then, and only from OpenStreetMap', async ({
	page,
	guard
}) => {
	const OSM = 'https://tile.openstreetmap.org';
	const asked: string[] = [];
	guard.allowOrigin(OSM);
	await page.route(`${OSM}/**`, (route) => {
		asked.push(route.request().headers().referer ?? '');
		return route.fulfill({
			contentType: 'image/svg+xml',
			headers: { 'access-control-allow-origin': '*' },
			body: '<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256"/>'
		});
	});
	await location(page, 'refusal');
	await start(page, '/admin/map');
	await page.getByRole('radio', { name: 'Live von OpenStreetMap', exact: true }).check();
	const reloaded = page.waitForEvent('load');
	await button(page, 'Karte speichern').click();
	await reloaded;
	await expect(
		page.getByRole('radio', { name: 'Live von OpenStreetMap', exact: true })
	).toBeChecked();

	await page.goto('/add');
	await openMap(page, 'Auf der Karte suchen');
	await expect(dialog(page).getByText(/deine IP-Adresse und den Ausschnitt/)).toBeVisible();
	await checkPage(page);
	expect(asked).toEqual([]);
	await inDialog(page, 'Nur Liste').click();
	await expect(inDialog(page, /^Dorfpumpe/)).toBeVisible();
	expect(asked).toEqual([]);
	if (await canDraw(page)) {
		await tab(page, 'Karte').check({ force: true });
		await inDialog(page, 'Karte zeigen').click();
		await expect.poll(() => asked.length).toBeGreaterThan(0);
		// OpenStreetMap wants to know the site, and gets no more than that.
		expect(new Set(asked)).toEqual(new Set([`${new URL(page.url()).origin}/`]));
		await expect(dialog(page).getByText(/^Live: OpenStreetMap sieht/)).toBeVisible();
	}
});

test.describe('with the service worker', () => {
	test.use({ serviceWorkers: 'allow' });

	test('its copy of the page gets the rules of the new picture, and holds nothing of the map', async ({
		page
	}) => {
		await start(page, '/admin/map');
		await page.evaluate(() => navigator.serviceWorker.ready);
		await page.waitForFunction(() => navigator.serviceWorker.controller !== null);
		const rules = () =>
			page.evaluate(async () => {
				const page = await caches.match('/index.html');
				return page?.headers.get('content-security-policy')?.includes('tile.openstreetmap.org');
			});
		await page.reload();
		await expect.poll(rules).toBe(true);
		await page.getByRole('radio', { name: 'Keine', exact: true }).check();
		const reloaded = page.waitForEvent('load');
		await button(page, 'Karte speichern').click();
		await reloaded;
		// Already now, not only after the next start.
		expect(await rules()).toBe(false);
		const kept = await page.evaluate(async () => {
			const [name] = await caches.keys();
			const cache = await caches.open(name);
			return (await cache.keys()).map(({ url }) => new URL(url).pathname);
		});
		expect(kept.length).toBeGreaterThan(10);
		expect(kept.filter((path) => /maplibre|^\/map\/|\/assets\/.*js$/.test(path))).toEqual([]);
	});
});
