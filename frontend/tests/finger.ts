import type { Locator } from '@playwright/test';

/**
 * A finger on `link` that goes by `across` and `down` px, in steps. Playwright has no gestures for touch, only their events: what the
 * browser itself does with a finger (scrolling, taking it away) is not in here.
 */
export async function swipe(link: Locator, across: number, down = 0): Promise<void> {
	await link.evaluate(
		async (element, [x, y]) => {
			const box = element.getBoundingClientRect();
			const [left, top] = [box.left + box.width * 0.7, box.top + box.height / 2];
			const send = (type: string, part: number) =>
				element.dispatchEvent(
					new PointerEvent(type, {
						bubbles: true,
						cancelable: true,
						composed: true,
						pointerId: 7,
						pointerType: 'touch',
						isPrimary: true,
						clientX: left + x * part,
						clientY: top + y * part
					})
				);
			send('pointerdown', 0);
			for (let step = 1; step <= 6; step += 1) {
				await new Promise((done) => setTimeout(done, 20));
				send('pointermove', step / 6);
			}
			send('pointerup', 1);
			// What a browser may still send after a way across; a finger that scrolls gets no click.
			if (Math.abs(x) > 1.7 * Math.abs(y)) (element as HTMLElement).click();
		},
		[across, down] as const
	);
}
