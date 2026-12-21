import { defineConfig, devices } from '@playwright/test';

// Browser tests against the production image (see ./dev e2e). The address is the one
// the app was told in PUBLIC_URL, so cookies, CSRF checks and the secure-context
// features of the browser behave as for a real install.
const baseURL = process.env.E2E_BASE_URL ?? 'http://localhost:8080';

export default defineConfig({
	testDir: './tests',
	testMatch: '*.spec.ts',
	outputDir: './test-results',
	// One test at a time, no retries: a test that fails only sometimes is a bug.
	workers: 1,
	fullyParallel: false,
	retries: 0,
	// A whole flow with axe on every page, in a slow emulated phone browser.
	timeout: 90_000,
	expect: { timeout: 10_000 },
	forbidOnly: true,
	reporter: [['list']],
	use: {
		baseURL,
		// German is the default language; the browser asks for it.
		locale: 'de-CH',
		// A service worker hides requests from page.route(); only tests/pwa.spec.ts allows it.
		serviceWorkers: 'block',
		trace: 'retain-on-failure',
		screenshot: 'only-on-failure'
	},
	projects: [
		{ name: 'phone-small', use: { ...devices['iPhone SE'] } },
		{ name: 'phone-large', use: { ...devices['iPhone 15 Pro Max'] } },
		{ name: 'desktop', use: { ...devices['Desktop Chrome'] } },
		// The main flow turned sideways.
		{
			name: 'phone-landscape',
			use: { ...devices['iPhone SE landscape'] },
			testMatch: 'flow.spec.ts'
		}
	]
});
