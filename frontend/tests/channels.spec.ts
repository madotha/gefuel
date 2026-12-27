import type { Page } from '@playwright/test';
import { checkPage, expect, expectNoOverflow, isDesktop, test } from './fixtures.ts';
import { freshInstance, newPassword, newUsername, signedIn } from './totp-flow.ts';

/**
 * Reminders by mail, Telegram and Discord: the pages. The install under test has no mail server and no bot, and nothing may go out: the
 * server's answers about a channel are stand-ins here; its own side is tested in the backend (tests/server/channels.rs). The switches of the
 * administration are real. The tests run in this order on one fresh database.
 */
const channels = (page: Page) => page.locator('#channels');
const row = (page: Page, name: string) =>
	channels(page).getByRole('listitem').filter({ hasText: name });
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
/** A button of a row: what it is for stands behind its text, for screen readers. */
const rowButton = (page: Page, what: string, name: string) =>
	row(page, name).getByRole('button', { name: new RegExp(`^${what} ?: ${name}$`) });
const settings = (page: Page) => (isDesktop(page) ? '/vehicles' : '/settings');

type Channel = Record<'kind' | 'state', string> & {
	offered: boolean;
	paused: boolean;
	target: string | null;
};
const channel = (kind: string, state = 'none', target: string | null = null): Channel => ({
	kind,
	state,
	target,
	offered: true,
	paused: false
});

/** The server's side of the channels. */
async function standIn(page: Page) {
	const all = ['mail', 'telegram', 'discord'].map((kind) => channel(kind));
	const set = (kind: string, state: string, target: string | null = null) =>
		Object.assign(
			all.find((one) => one.kind === kind)!,
			{ state, target }
		);
	await page.route('**/api/v1/me/channels**', async (route) => {
		const request = route.request();
		const [kind, action] = new URL(request.url()).pathname.split('/').slice(5);
		const body = request.postDataJSON() as { code?: string; address?: string } | null;
		if (request.method() === 'GET') return route.fulfill({ json: { channels: all } });
		if (request.method() === 'DELETE') {
			set(kind, 'none');
			return route.fulfill({ status: 204 });
		}
		if (action === 'test') return route.fulfill({ json: { result: 'sent' } });
		if (action === 'confirm') {
			if (body?.code !== '123456')
				return route.fulfill({
					status: 422,
					contentType: 'application/problem+json',
					json: { code: 'validation', errors: [{ field: 'code', code: 'wrong' }] }
				});
			return route.fulfill({ json: set('mail', 'confirmed', 'a…@example.org') });
		}
		const link = kind === 'telegram' ? 'https://t.me/example_bot?start=made-up' : null;
		const made =
			kind === 'discord'
				? set(kind, 'confirmed')
				: set(kind, 'pending', kind === 'mail' ? 'a…@example.org' : null);
		return route.fulfill({ status: 201, json: { channel: made, link } });
	});
	return set;
}

test('nothing is offered until an admin switches it on and the server has what it needs', async ({
	page
}) => {
	await freshInstance(page);
	await page.goto(settings(page));
	await expect(page.locator('#push')).toBeVisible();
	await expect(channels(page)).toHaveCount(0);

	await page.goto('/admin/features');
	for (const name of ['per E-Mail', 'über Telegram', 'über Discord']) {
		const toggle = page.getByRole('switch', { name: `Erinnerungen ${name} erlauben` });
		await expect(toggle).toBeEnabled();
		await expect(toggle).not.toBeChecked();
		await toggle.click();
		await expect(toggle).toBeChecked();
		await expect(toggle).toBeEnabled();
	}
	await expect(page.getByText('Es fehlt noch der Mailserver')).toBeVisible();
	await expect(page.getByText('Es fehlt noch der Bot')).toBeVisible();
	await checkPage(page);

	// Only Discord needs nothing of the server.
	await page.goto(settings(page));
	await expect(row(page, 'Discord')).toBeVisible();
	await expect(channels(page).getByText('E-Mail', { exact: true })).toHaveCount(0);
	await expect(channels(page).getByText('Telegram', { exact: true })).toHaveCount(0);
});

test('an address that is not Discord’s is refused by the server', async ({ page, guard }) => {
	guard.allowFailedLoad(/^\/api\/v1\/me\/channels\/discord$/);
	await signedIn(page, newUsername, newPassword);
	await page.goto(settings(page));
	await rowButton(page, 'Einrichten', 'Discord').click();
	await page.getByLabel('Webhook-Adresse').fill('https://example.org/api/webhooks/1/made-up');
	await button(page, 'Einrichten').click();
	await expect(page.getByText('Das ist keine Webhook-Adresse von Discord.')).toBeVisible();
});

test('mail with a code, Telegram with the bot, a test message, and removed again', async ({
	page,
	guard
}) => {
	guard.allowFailedLoad(/^\/api\/v1\/me\/channels\/mail\/confirm$/);
	const set = await standIn(page);
	await signedIn(page, newUsername, newPassword);
	await page.goto(settings(page));

	await rowButton(page, 'Einrichten', 'E-Mail').click();
	await page.getByLabel('E-Mail-Adresse').fill('anna@example.org');
	await button(page, 'Code senden').click();
	const code = page.getByLabel('Code', { exact: true });
	await expect(code).toBeFocused();
	await code.fill('000000');
	await button(page, 'Bestätigen').click();
	await expect(page.getByText('Der Code stimmt nicht.')).toBeVisible();
	await expectNoOverflow(page, 'the code for an address');
	await checkPage(page);
	await code.fill('123456');
	await button(page, 'Bestätigen').click();
	await expect(row(page, 'E-Mail').getByText('Eingeschaltet: a…@example.org')).toBeVisible();

	await rowButton(page, 'Einrichten', 'Telegram').click();
	await button(page, 'Weiter').click();
	await expect(page.getByRole('link', { name: 'Telegram öffnen' })).toHaveAttribute(
		'href',
		'https://t.me/example_bot?start=made-up'
	);
	await expect(page.getByText('Warte auf Telegram')).toBeVisible();
	// The bot has heard of the person: the page finds out by itself.
	set('telegram', 'confirmed');
	await expect(page.getByText('Telegram ist eingerichtet.')).toBeVisible();

	await button(page, 'Testnachricht an E-Mail').click();
	await expect(page.getByText('Gesendet an E-Mail.')).toBeVisible();
	await rowButton(page, 'Entfernen', 'E-Mail').click();
	await expect(page.getByText('E-Mail ist entfernt.')).toBeVisible();
	await expect(rowButton(page, 'Einrichten', 'E-Mail')).toBeVisible();
	await expectNoOverflow(page, 'the ways for reminders');
	await checkPage(page);
});

test('the link in a mail works without signing in, only after a tap, and never says whose it is', async ({
	page
}) => {
	const calls: string[] = [];
	page.on('request', (request) => {
		if (request.url().includes('/channels/unsubscribe/')) calls.push(request.method());
	});
	await page.goto('/unsubscribe#made-up-token');
	await expect(
		page.getByRole('heading', { level: 1, name: 'Erinnerungen abbestellen' })
	).toBeVisible();
	await expect(page).toHaveURL(/\/unsubscribe$/);
	await checkPage(page);
	expect(calls).toEqual([]);
	await button(page, 'Abbestellen').click();
	await expect(page.getByText('An diese Adresse kommen keine Erinnerungen mehr.')).toBeVisible();
	expect(calls).toEqual(['POST']);
});
