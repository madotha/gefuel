import type { Page } from '@playwright/test';
import { checkPage, expect, isDesktop, test } from './fixtures.ts';
import { ask, freshInstance } from './totp-flow.ts';

/**
 * Dragging the rows of the page "Adjust the overview" with a mouse, so on the desktop. The places have unit tests
 * (src/lib/dashboard/arrange.test.ts), and what is chosen with the buttons is in board.spec.ts.
 */

const today = new Date('2026-03-20T12:00:00Z');
const list = (page: Page) => page.getByRole('region', { name: 'Auf der Übersicht' });
const status = (page: Page) => page.locator('[data-status]');
const stored = async (page: Page): Promise<string[] | null> =>
	(await ask(page.context(), '/me', undefined, 'GET')).board.tiles;

test('a row is dragged with the mouse, and Escape gives up; a finger has the buttons', async ({
	page
}) => {
	test.setTimeout(120_000);
	await page.clock.setFixedTime(today);
	await freshInstance(page);
	const before = ['consumption', 'fuel_per_100', 'since_last', 'price'];
	await ask(page.context(), '/me/board', { tiles: before }, 'PATCH');
	await page.goto('/settings/board');
	const row = (tile: string) => list(page).locator(`[data-tile="${tile}"]`);
	const handle = (tile: string) => row(tile).locator('[data-handle]');
	await expect(row('price')).toBeVisible();
	if (!isDesktop(page)) {
		await expect(handle('price')).toBeHidden();
		return;
	}
	const middle = async (tile: string) => {
		const box = (await handle(tile).boundingBox())!;
		return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
	};
	const order = () =>
		list(page)
			.getByRole('listitem')
			.evaluateAll((all) => all.map((element) => (element as HTMLElement).dataset.tile));
	const height = () => page.evaluate(() => [scrollY, document.documentElement.scrollHeight]);
	const carry = async (tile: string, to: string) => {
		const [start, end] = [await middle(tile), await middle(to)];
		await page.mouse.move(start.x, start.y);
		await page.mouse.down();
		await page.mouse.move(start.x + 30, (start.y + end.y) / 2, { steps: 4 });
		await page.mouse.move(start.x + 30, end.y, { steps: 4 });
	};

	// Held, the page keeps its place and its height; given up, everything is as before, also when the button is let go after it.
	const page0 = await height();
	await carry('consumption', 'since_last');
	await expect(row('consumption')).toHaveClass(/held/);
	expect(await height()).toEqual(page0);
	await page.keyboard.press('Escape');
	await expect(row('consumption')).not.toHaveClass(/held/);
	await page.mouse.up();
	expect(await order()).toEqual(before);
	await expect(page).toHaveURL(/\/settings\/board$/);
	expect(await stored(page)).toEqual(before);

	// Ctrl and the main button is the context menu of a Mac; a menu that opens ends it, and so does a button let go unseen.
	const start = await middle('price');
	await page.mouse.move(start.x, start.y);
	await page.keyboard.down('Control');
	await page.mouse.down();
	await page.mouse.move(start.x, start.y - 70, { steps: 3 });
	await expect(row('price')).not.toHaveClass(/held/);
	await page.mouse.up();
	await page.keyboard.up('Control');
	for (const [type, how] of [
		['contextmenu', {}],
		['pointermove', { buttons: 0, pointerType: 'mouse' }]
	] as const) {
		await carry('consumption', 'since_last');
		await expect(row('consumption')).toHaveClass(/held/);
		await handle('consumption').dispatchEvent(type, how);
		await expect(row('consumption')).not.toHaveClass(/held/);
		await page.mouse.up();
	}
	// A finger on the handle holds nothing, and the page may scroll with it.
	const finger = { button: 0, buttons: 1, pointerId: 7, pointerType: 'touch' };
	await handle('price').dispatchEvent('pointerdown', finger);
	await expect(row('price')).not.toHaveClass(/held/);
	await expect(handle('price')).toHaveCSS('touch-action', 'auto');
	expect(await order()).toEqual(before);
	expect(await stored(page)).toEqual(before);

	// Dropped, down and then up, one right after the other: both are saved, in this order.
	await carry('consumption', 'since_last');
	await page.mouse.up();
	await expect.poll(order).toEqual(['fuel_per_100', 'since_last', 'consumption', 'price']);
	await expect(status(page)).toHaveText('Ø Verbrauch, Platz 3 von 4');
	await carry('price', 'fuel_per_100');
	await page.mouse.up();
	const after = ['price', 'fuel_per_100', 'since_last', 'consumption'];
	await expect.poll(order).toEqual(after);
	await expect.poll(() => stored(page)).toEqual(after);
	expect(await height()).toEqual(page0);
	await checkPage(page);
});
