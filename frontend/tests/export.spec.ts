import { readFile } from 'node:fs/promises';
import type { Page } from '@playwright/test';
import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import { expectHome, firstRunToTotpStep } from './totp-flow.ts';

/**
 * Downloading the exports: the backup from the settings and the CSV from a vehicle's page, as files
 * that the browser saves without leaving the page; a failed export says so. What the files hold is
 * tested against the API (backend/crates/gefuel/tests/export.rs); this is the way through the app.
 */

const button = (page: Page, name: RegExp) => page.getByRole('button', { name });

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

test('the backup and the CSV download without leaving the page, and a failure is told', async ({
	page,
	guard
}) => {
	await firstRunToTotpStep(page);
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await page.getByRole('button', { name: 'Überspringen', exact: true }).click();
	await expectHome(page);
	const made = await call(page, 'POST', '/vehicles', {
		name: 'Kombi',
		fuel_type: 'petrol',
		currency: 'CHF'
	});
	expect(made.status).toBe(201);
	const vehicle = made.json.id as string;
	const stop = await call(page, 'POST', `/vehicles/${vehicle}/fuel-stops`, {
		occurred_at: '2026-03-08T08:00:00+01:00',
		odometer_km: '10000',
		volume_l: '40',
		price_entry: 'total',
		pump_total: '80.00',
		station_name: '=SUM(1+1)'
	});
	expect(stop.status).toBe(201);

	// The backup, from the settings.
	// On the desktop it is a section of its own.
	const place = isDesktop(page) ? '/settings/export' : '/settings';
	await page.goto(place);
	await expect(page.getByRole('heading', { name: 'Exportieren', exact: true })).toBeVisible();
	await checkPage(page);
	const backupDownload = page.waitForEvent('download');
	await button(page, /Alle meine Daten/).click();
	const backup = await backupDownload;
	expect(backup.suggestedFilename()).toMatch(/^gefuel-backup-\d{4}-\d{2}-\d{2}\.json$/);
	const backupJson = JSON.parse(await readFile((await backup.path()) as string, 'utf8'));
	expect(backupJson.format).toBe('gefuel-backup');
	expect(backupJson.vehicles[0].stops).toHaveLength(1);
	// The page stays where it is and says what happened.
	await expect(page).toHaveURL(new RegExp(`${place}$`));
	await expect(
		page.getByRole('status').filter({ hasText: /^Gespeichert: gefuel-backup/ })
	).toBeVisible();

	// The CSV of the vehicle, from its own page.
	await page.goto(`/vehicles/${vehicle}`);
	await expect(page.getByRole('heading', { name: 'Exportieren', exact: true })).toBeVisible();
	const csvDownload = page.waitForEvent('download');
	await button(page, /Tankstopps als CSV exportieren/).click();
	const csv = await csvDownload;
	expect(csv.suggestedFilename()).toMatch(/^gefuel-kombi-\d{4}-\d{2}-\d{2}\.csv$/);
	const text = await readFile((await csv.path()) as string, 'utf8');
	expect(text.startsWith('\uFEFFstop_id,occurred_at,')).toBe(true);
	// A station that looks like a formula does not run as one.
	expect(text).toContain(",'=SUM(1+1),");
	await expect(page).toHaveURL(new RegExp(`/vehicles/${vehicle}$`));

	// A failed export says so and the page stays usable (the failed request is on purpose).
	guard.allowFailedLoad(/\/export\.csv$/);
	await page.route('**/export.csv', (route) =>
		route.fulfill({
			status: 500,
			contentType: 'application/problem+json',
			body: JSON.stringify({ code: 'internal' })
		})
	);
	await button(page, /Tankstopps als CSV exportieren/).click();
	await expect(
		page.getByRole('alert').filter({ hasText: 'Der Export hat nicht geklappt.' })
	).toBeVisible();
	await checkPage(page);
});
