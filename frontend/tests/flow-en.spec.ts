import { test } from './fixtures.ts';
import { english, firstRun } from './flow.ts';

// Same flow in English (language switch on the login page). Needs a fresh database.
test('first run in English', { tag: '@one-size' }, async ({ page }) => {
	await firstRun(page, english);
});
