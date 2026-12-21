import { test } from './fixtures.ts';
import { firstRun, german } from './flow.ts';

// Needs a fresh database (./dev e2e recreates it before this file runs).
test('first run in German: login, new password, wizard, start page, sign out and in', async ({
	page
}) => {
	await firstRun(page, german);
});
