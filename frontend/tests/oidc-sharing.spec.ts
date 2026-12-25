import type { Page } from '@playwright/test';
import { expect, newDevice, test } from './fixtures.ts';
import { countStrict, roomFor } from './limits.ts';
import { checkPage, expectHome, firstRunToTotpStep, signOut, skipVehicle } from './totp-flow.ts';

/**
 * Sharing a vehicle with single sign-on (the test identity provider, see oidc.spec.ts): the way to the provider and back
 * loads the page again, for the step-up and for the sign-in that a link to a vehicle asks for. Needs a fresh database.
 */
const providerOrigin = 'http://oidc:9090';
const provider = 'Test-\u2060ID';

// A step that finds nothing to tap ends the test soon.
test.use({ actionTimeout: 15_000 });

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const sheet = (page: Page) => page.getByRole('dialog');

/** On its label, which waits until the sheet stands still. */
const readOnly = (page: Page) =>
	sheet(page).locator('.segments label').filter({ hasText: 'Nur lesen' }).click();

async function atProvider(page: Page, who: string): Promise<void> {
	await expect(page).toHaveURL(new RegExp(`^${providerOrigin}/authorize\\?`));
	await page.getByLabel('Subject', { exact: true }).fill(who);
	await button(page, 'Continue').click();
}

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

/** The server asks once to confirm who the user is, as it does ten minutes after the last sign-in. */
async function askForStepUp(page: Page, method: string, path: RegExp): Promise<void> {
	let asked = false;
	await page.route(
		(url) => path.test(url.pathname),
		(route) => {
			if (asked || route.request().method() !== method) return route.fallback();
			asked = true;
			return route.fulfill({
				status: 403,
				contentType: 'application/problem+json',
				body: JSON.stringify({ status: 403, code: 'reauthentication_required' })
			});
		}
	);
}

test('the choice survives the step-up at the provider, and a link the sign-in there', async ({
	page,
	browser,
	guard
}) => {
	test.setTimeout(240_000);
	guard.allowOrigin(providerOrigin);
	countStrict(page.context());
	guard.allowFailedLoad(
		/^\/api\/v1\/vehicles\/[\w-]+\/(members|invitations|transfer)$/,
		/^\/api\/v1\/admin\/instance$/
	);
	const confirm = async (who = 'e2e-admin') => {
		await roomFor(1);
		await button(page, 'Mit Test-ID bestätigen').click();
		await atProvider(page, who);
	};

	await firstRunToTotpStep(page);
	await button(page, 'Überspringen').click();
	await button(page, `${provider} verbinden`).click();
	await atProvider(page, 'e2e-admin');
	await button(page, 'Weiter').click();
	await skipVehicle(page);
	await expectHome(page);
	const made = await call(page, 'POST', '/vehicles', { name: 'Kombi', fuel_type: 'petrol' });
	expect(made.status).toBe(201);
	const vehicle = `/vehicles/${made.json.id}`;

	// Alex signs up through the provider, on a device of their own.
	const invitation = await call(page, 'POST', '/invitations', { note: null });
	const context = await newDevice(browser);
	countStrict(context);
	const alex = await context.newPage();
	await alex.goto(`/invite${new URL(invitation.json.link).hash}`);
	await alex.getByLabel('Benutzername', { exact: true }).fill('alex');
	await button(alex, `Mit ${provider} registrieren`).click();
	await atProvider(alex, 'Alex');
	await expectHome(alex);

	// The switch: back from the provider it is asked again, one tap finishes it.
	await page.goto('/admin/features');
	const list = page.getByRole('switch', { name: 'Aus der Liste', exact: true });
	await expect(list).toBeEnabled();
	await askForStepUp(page, 'PUT', /\/admin\/instance$/);
	await list.click();
	await confirm();
	await expect(page).toHaveURL(/\/admin\/features\?oidc=reauthenticated$/);
	await expect(
		sheet(page).getByRole('heading', { name: '„Aus der Liste“ einschalten?' })
	).toBeVisible();
	await checkPage(page);
	await button(page, 'Einschalten').click();
	await expect(sheet(page)).toBeHidden();
	await expect(list).toBeChecked();

	// Adding: the sheet is open again on the vehicle's page, with the search, the person and the role.
	await page.goto(vehicle);
	await button(page, 'Person hinzufügen').click();
	await sheet(page).getByRole('searchbox').fill('alex');
	await sheet(page).locator('.person').filter({ hasText: 'Alex Example' }).click();
	await readOnly(page);
	await askForStepUp(page, 'POST', /\/members$/);
	await button(page, 'Alex Example hinzufügen').click();
	await confirm();
	await expect(page).toHaveURL((url) => url.pathname === vehicle);
	await expect(sheet(page).getByText('Bestätigt. Du kannst jetzt fortfahren.')).toBeVisible();
	await expect(sheet(page).getByRole('searchbox')).toHaveValue('alex');
	await expect(sheet(page).getByRole('radio', { name: 'Nur lesen', exact: true })).toBeChecked();
	expect((await call(page, 'GET', `${vehicle}/members`)).json).toEqual([]);
	await checkPage(page);
	await button(page, 'Alex Example hinzufügen').click();
	await expect(page.locator('.messages')).toContainText('Alex Example hat jetzt Zugriff.');

	// Handing over: someone else at the provider changes nothing; the question is there again.
	const row = page.locator('.sharing > section').getByRole('button', { name: /^Alex Example/ });
	await row.click();
	await button(page, 'An Alex Example übertragen').click();
	await askForStepUp(page, 'POST', /\/transfer$/);
	await button(page, 'Jetzt übertragen').click();
	await confirm('stranger');
	await expect(
		sheet(page).getByRole('heading', { name: 'An Alex Example übertragen?' })
	).toBeVisible();
	await expect(sheet(page).getByRole('alert')).toBeVisible();
	await button(page, 'Abbrechen').click();
	await button(page, 'Aus dem Fahrzeug entfernen').click();
	await button(page, 'Entfernen').click();
	await expect(row).toHaveCount(0);

	// A link: the role is still chosen.
	await button(page, 'Link erstellen').click();
	await readOnly(page);
	await askForStepUp(page, 'POST', /\/invitations$/);
	await sheet(page).getByRole('button', { name: 'Link erstellen', exact: true }).click();
	await confirm();
	await expect(sheet(page).getByRole('radio', { name: 'Nur lesen', exact: true })).toBeChecked();
	await sheet(page).getByRole('button', { name: 'Link erstellen', exact: true }).click();
	const link = new URL(await page.getByLabel('Link', { exact: true }).inputValue());

	// Alex opens it signed out and signs in at the provider: the invitation is there afterwards.
	await signOut(alex);
	// Checked twice, the sign-in, and accepted.
	await roomFor(4);
	const seen: string[] = [];
	alex.on('request', (request) =>
		seen.push(`${request.url()} ${request.headers().referer ?? ''} ${request.postData() ?? ''}`)
	);
	await alex.goto(`/invite${link.hash}`);
	await button(alex, 'Anmelden').click();
	await button(alex, `Mit ${provider} anmelden`).click();
	await atProvider(alex, 'Alex');
	await button(alex, 'Annehmen').click();
	await expect(alex.getByRole('heading', { level: 1, name: 'Kombi', exact: true })).toBeVisible();
	// The token went to the two API routes for it and nowhere else.
	const token = link.hash.slice(1);
	const carriers = seen.filter((line) => line.includes(token));
	expect(carriers.length).toBeGreaterThan(0);
	for (const line of carriers) {
		expect(line).toMatch(/^http:\/\/localhost:8080\/api\/v1\/invitations\/(check|join) /);
	}
	await context.close();
});
