import { defineConfig, devices } from '@playwright/test';

// Browser tests against the production image (see ./dev e2e). The address is the one
// the app was told in PUBLIC_URL, so cookies, CSRF checks and the secure-context
// features of the browser behave as for a real install.
const baseURL = process.env.E2E_BASE_URL ?? 'http://localhost:8080';

// The texts in English are read on phone-small only (the narrowest, and the size of the short local gate): the tests
// with this tag do not run on the other sizes.
const notHere = /@one-size/;
// The desktop layout: the phones do not have it.
const wide = ['desktop.spec.ts', 'history-table.spec.ts', 'history-select.spec.ts'];

const DESKTOP_ENGINES = [
	...wide,
	'add-stop.spec.ts',
	'dashboard.spec.ts',
	'news.spec.ts',
	// The browser itself makes the picture small.
	'photo.spec.ts',
	'search.spec.ts'
];

// Without a graphics chip, drawing the two or three pixels per point of a phone takes longer than most tests: one is
// enough for texts, positions and behaviour, and the layout is the same. E2E_REAL_LOOK=on draws as the phones do.
const density = process.env.E2E_REAL_LOOK === 'on' ? {} : { deviceScaleFactor: 1 };

export default defineConfig({
	testDir: './tests',
	testMatch: '*.spec.ts',
	outputDir: './test-results',
	// One test at a time, no retries: a test that fails only sometimes is a bug.
	workers: 1,
	fullyParallel: false,
	retries: 0,
	// A whole flow with axe on every page, in a slow emulated phone browser.
	timeout: process.env.E2E_SLOW ? 300_000 : 90_000,
	expect: { timeout: 10_000 },
	forbidOnly: true,
	reporter: [['list']],
	use: {
		baseURL,
		// German is the default language; the browser asks for it.
		locale: 'de-CH',
		// A service worker hides requests from page.route(); only pwa and offline allow it.
		serviceWorkers: 'block',
		trace: 'retain-on-failure',
		screenshot: 'only-on-failure'
	},
	projects: [
		{ name: 'phone-small', use: { ...devices['iPhone SE'], ...density }, testIgnore: wide },
		{
			name: 'phone-large',
			use: { ...devices['iPhone 15 Pro Max'], ...density },
			// The windows of small-windows are the same on every phone: phone-small has them.
			testIgnore: [...wide, 'small-windows.spec.ts'],
			grepInvert: notHere
		},
		{
			name: 'desktop',
			use: { ...devices['Desktop Chrome'] },
			// Selecting on the phone; the desktop's own way is in history-select.
			testIgnore: 'history-select-phone.spec.ts',
			grepInvert: notHere
		},
		// The desktop layout in the engines of Safari and Firefox. Not part of any check on its own: run it before a release that
		// changes that layout, e.g. E2E_TESTS='desktop:desktop-safari desktop:desktop-firefox' ./dev e2e
		{
			name: 'desktop-safari',
			use: { ...devices['Desktop Safari'], ...density },
			testMatch: DESKTOP_ENGINES,
			grepInvert: notHere
		},
		{
			name: 'desktop-firefox',
			use: { ...devices['Desktop Firefox'] },
			testMatch: DESKTOP_ENGINES,
			grepInvert: notHere
		},
		// The main flow turned sideways.
		{
			name: 'phone-landscape',
			use: { ...devices['iPhone SE landscape'], ...density },
			testMatch: 'flow.spec.ts'
		}
	]
});
