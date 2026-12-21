import { expect, test } from './fixtures.ts';
import {
	answerTo,
	checkPage,
	confirmSetUp,
	expectHome,
	finishWizard,
	firstRunToTotpStep,
	nextStep,
	passwordStep,
	signOut,
	startSetUp,
	wrongCode
} from './totp-flow.ts';
import { codeAt, nowStep } from './otp.ts';

// Needs a fresh database (./dev e2e recreates it before this file runs).
test('TOTP: set up in the wizard, then sign in with a code; wrong and replayed codes are refused', async ({
	page,
	guard
}) => {
	// Wrong and replayed codes are answered with 422 on purpose.
	guard.allowFailedLoad(/^\/api\/v1\/auth\/totp$/, /^\/api\/v1\/me\/totp\/confirm$/);
	await firstRunToTotpStep(page);
	await checkPage(page);
	const secret = await startSetUp(page);
	await checkPage(page);

	// A wrong code is refused, the right one switches TOTP on.
	const step = nowStep();
	const wrong = codeAt(secret, step) === '000000' ? '111111' : '000000';
	await page.getByLabel('Code aus der App', { exact: true }).fill(wrong);
	expect(await answerTo(page, '/api/v1/me/totp/confirm', 'Einschalten')).toBe(422);
	await expect(page.getByText(wrongCode)).toBeVisible();
	await confirmSetUp(page, secret, step);
	await checkPage(page);
	await finishWizard(page);
	await signOut(page);

	// Sign in: the password, then the code. A wrong code and the code already used at
	// the set-up (replay) are refused; the next code signs in.
	await passwordStep(page);
	await checkPage(page);
	const codeField = page.getByLabel('Code', { exact: true });
	await codeField.fill(wrong);
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(422);
	await expect(page.getByText(wrongCode)).toBeVisible();
	await codeField.fill(codeAt(secret, step));
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(422);
	await expect(page).toHaveURL(/\/login$/);
	await checkPage(page);
	await codeField.fill(codeAt(secret, nextStep(step)));
	expect(await answerTo(page, '/api/v1/auth/totp', 'Anmelden')).toBe(200);
	await expectHome(page);
	// The two wrong codes are reported: someone else may know the password.
	await expect(
		page.getByText(/Seit deiner letzten Anmeldung wurde für dein Konto 2-mal ein falscher Code/)
	).toBeVisible();
	await checkPage(page);

	// The settings say so.
	await page.getByRole('link', { name: 'Einstellungen', exact: true }).click();
	await expect(page.getByRole('heading', { level: 1, name: 'Einstellungen' })).toBeVisible();
	await expect(page.getByText('Ein', { exact: true })).toBeVisible();
	await expect(page.getByText('10', { exact: true })).toBeVisible();
	await checkPage(page);
});
