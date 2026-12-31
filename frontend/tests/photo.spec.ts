import type { Page } from '@playwright/test';
import { checkPage, expect, newDevice, test } from './fixtures.ts';
import { acceptElsewhere, ask, freshInstance, signedIn } from './totp-flow.ts';
import { button } from './vehicle-pages.ts';

/**
 * The photo of a vehicle in the app: added, shown, replaced, taken away, and what a member sees of it. Who may do what, the limits and what
 * happens to the bytes are tested in the backend. One fresh database.
 */

const mia = { username: 'mia', display_name: 'Mia', password: 'ein langes Passwort 1' };

const card = (page: Page) =>
	page.getByRole('button', { name: 'Foto von Kombi, öffnen', exact: true });
const sheet = (page: Page) => page.getByRole('dialog', { name: 'Foto', exact: true });
const add = (page: Page) => page.getByRole('button', { name: /^Foto hinzufügen/ });

/** A picture as a camera would have made it, only larger than it may be stored. */
async function picture(page: Page, colour: string, type = 'image/png') {
	const data = await page.evaluate(
		([fill, kind]) => {
			const canvas = document.createElement('canvas');
			[canvas.width, canvas.height] = [2400, 1200];
			const context = canvas.getContext('2d')!;
			context.fillStyle = fill;
			context.fillRect(0, 0, 2400, 1200);
			return canvas.toDataURL(kind).split(',')[1];
		},
		[colour, type] as const
	);
	return { name: 'bild.png', mimeType: type, buffer: Buffer.from(data, 'base64') };
}

/** Size and colour in the middle of what the card shows. */
const seen = (page: Page) =>
	card(page)
		.locator('img')
		.evaluate(async (img: HTMLImageElement) => {
			await img.decode();
			const canvas = document.createElement('canvas');
			[canvas.width, canvas.height] = [1, 1];
			const context = canvas.getContext('2d')!;
			context.drawImage(img, img.naturalWidth / 2, img.naturalHeight / 2, 1, 1, 0, 0, 1, 1);
			const [red, green, blue] = context.getImageData(0, 0, 1, 1).data;
			const main = red > 150 ? 'red' : blue > 150 ? 'blue' : `${red} ${green} ${blue}`;
			return `${img.naturalWidth} x ${img.naturalHeight} ${main}`;
		});

async function choose(
	page: Page,
	start: () => Promise<void>,
	file: Awaited<ReturnType<typeof picture>>
) {
	const chooser = page.waitForEvent('filechooser');
	await start();
	await (await chooser).setFiles(file);
}

test('added, looked at, replaced and removed; a member sees it and changes nothing', async ({
	page,
	browser,
	guard
}) => {
	test.setTimeout(120_000);
	await freshInstance(page);
	const kombi = await ask(page.context(), '/vehicles', {
		name: 'Kombi',
		fuel_type: 'diesel',
		currency: 'CHF'
	});
	const path = `/vehicles/${kombi.id}`;
	await page.goto(path);
	await expect(add(page)).toBeVisible();
	await expect(card(page)).toHaveCount(0);
	await checkPage(page);

	// No picture: said in words, and nothing was sent.
	const text = { name: 'bild.jpg', mimeType: 'image/jpeg', buffer: Buffer.from('no picture') };
	await choose(page, () => add(page).click(), text);
	await expect(
		page.getByText('Dieses Bild lässt sich nicht lesen.', { exact: false })
	).toBeVisible();

	await choose(page, () => add(page).click(), await picture(page, '#e01010'));
	await expect(card(page)).toBeVisible();
	await expect(page.getByText('Foto gespeichert.', { exact: true })).toBeVisible();
	await expect(add(page)).toHaveCount(0);
	await expect(card(page)).toBeFocused();
	expect(await seen(page)).toBe('1600 x 800 red');
	await checkPage(page);

	// All of it in the sheet; "Back" closes it.
	await card(page).click();
	await expect(sheet(page).getByRole('img', { name: 'Foto von Kombi' })).toBeVisible();
	await checkPage(page);
	await page.goBack();
	await expect(sheet(page)).toBeHidden();
	await expect(card(page)).toBeFocused();
	await card(page).click();
	const another = sheet(page).getByRole('button', { name: 'Anderes Foto wählen' });
	await choose(page, () => another.click(), await picture(page, '#1010e0', 'image/webp'));
	await expect(sheet(page)).toBeHidden();
	await expect.poll(() => seen(page)).toBe('1600 x 800 blue');

	// A member has the picture and the file, and no way to change it.
	const invited = await ask(page.context(), `${path}/invitations`, { role: 'member' });
	const device = await newDevice(browser);
	const his = await device.newPage();
	const account = await ask(page.context(), '/invitations', { note: null });
	await acceptElsewhere(page, account.link, mia);
	await signedIn(his, mia.username, mia.password);
	await ask(device, '/invitations/join', { token: new URL(invited.link).hash.slice(1) });
	await his.goto(path);
	expect(await seen(his)).toBe('1600 x 800 blue');
	await card(his).click();
	const download = his.waitForEvent('download');
	await sheet(his).getByRole('button', { name: 'Foto herunterladen' }).click();
	expect((await download).suggestedFilename()).toBe('gefuel-foto.jpg');
	await expect(sheet(his).getByRole('button', { name: 'Anderes Foto wählen' })).toHaveCount(0);
	await expect(sheet(his).getByRole('button', { name: 'Foto entfernen' })).toHaveCount(0);
	await checkPage(his);
	await his.goBack();

	// Without a connection the picture is just not there, and back again with it.
	const picturePath = /\/photo\?v=/;
	guard.allowFailedLoad(/\/photo$/);
	await page.route(picturePath, (route) => route.abort());
	await page.reload();
	await expect(button(page, 'Fahrzeug löschen')).toBeVisible();
	await expect(card(page)).toHaveCount(0);
	await page.unroute(picturePath);
	await page.evaluate(() => dispatchEvent(new Event('online')));
	await expect.poll(() => seen(page)).toBe('1600 x 800 blue');

	// Removing asks first.
	await card(page).click();
	await sheet(page).getByRole('button', { name: 'Foto entfernen' }).click();
	await sheet(page).getByRole('button', { name: 'Abbrechen', exact: true }).click();
	await sheet(page).getByRole('button', { name: 'Foto entfernen' }).click();
	await checkPage(page);
	await sheet(page).getByRole('button', { name: 'Foto entfernen', exact: true }).click();
	await expect(sheet(page)).toBeHidden();
	await expect(page.getByText('Foto entfernt.', { exact: true })).toBeVisible();
	await expect(add(page)).toBeFocused();
	await his.reload();
	await expect(his.getByRole('heading', { level: 1, name: 'Kombi' })).toBeVisible();
	await expect(card(his)).toHaveCount(0);
	await expect(add(his)).toHaveCount(0);
	await device.close();

	// Removed on another device while it is open here: it closes, and "Back" still leads back.
	await choose(page, () => add(page).click(), await picture(page, '#e01010'));
	await card(page).click();
	await expect(sheet(page)).toBeVisible();
	await ask(page.context(), `${path}/photo`, undefined, 'DELETE');
	await sheet(page).getByRole('button', { name: 'Foto entfernen' }).click();
	await sheet(page).getByRole('button', { name: 'Foto entfernen', exact: true }).click();
	await expect(sheet(page)).toBeHidden();
	await expect(page).toHaveURL(new RegExp(`${path}$`));
	await expect(add(page)).toBeVisible();

	// Switched off by the admin, nothing of it is left on the page.
	await page.goto('/admin/features');
	const photos = page.getByRole('switch', { name: 'Fotos von Fahrzeugen' });
	await expect(photos).toBeChecked();
	await photos.click();
	await expect(photos).not.toBeChecked();
	await expect(page.getByText('Gespeichert.', { exact: true })).toBeVisible();
	await page.goto(path);
	await expect(button(page, 'Fahrzeug löschen')).toBeVisible();
	await expect(add(page)).toHaveCount(0);
});
