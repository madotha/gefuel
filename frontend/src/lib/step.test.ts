import { beforeEach, expect, it, vi } from 'vitest';

const app = vi.hoisted(() => ({
	push: vi.fn(async () => {}),
	navigating: { complete: null as Promise<void> | null },
	page: { url: new URL('https://gefuel.example.org/vehicles/1') }
}));
vi.mock('$app/navigation', () => ({ pushState: app.push }));
vi.mock('$app/state', () => ({ navigating: app.navigating, page: app.page }));

import { pushState } from './step.ts';

let finish: () => void;
beforeEach(() => {
	app.push.mockClear();
	app.page.url = new URL('https://gefuel.example.org/vehicles/1');
	app.navigating.complete = null;
});
const changing = () => {
	app.navigating.complete = new Promise<void>((done) => (finish = done));
};

it('adds the step at once on a page that stands', () => {
	void pushState('', { stop: 'edit' });
	expect(app.push).toHaveBeenCalledOnce();
});

it('waits for the end of a page change, and counts two taps once', async () => {
	changing();
	const taps = [pushState('', { stop: 'edit' }), pushState('', { stop: 'edit' })];
	await Promise.resolve();
	expect(app.push).not.toHaveBeenCalled();
	finish();
	await Promise.all(taps);
	expect(app.push).toHaveBeenCalledOnce();
	expect(app.push).toHaveBeenCalledWith('', { stop: 'edit' });
});

it('drops a tap on a page that is gone by then', async () => {
	changing();
	const tap = pushState('', { stop: 'edit' });
	app.page.url = new URL('https://gefuel.example.org/vehicles/2');
	finish();
	await tap;
	expect(app.push).not.toHaveBeenCalled();
});
