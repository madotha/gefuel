import { afterEach, beforeEach, expect, it, vi } from 'vitest';

let loaded: () => void;
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	refreshAll: () => new Promise<void>((done) => (loaded = done))
}));
vi.mock('$app/state', () => ({ page: { route: { id: '/history' }, params: {} } }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('./open.ts', () => ({ closeEntry: vi.fn() }));

import { api, type BatchResult, type FuelStop } from '#lib/api/client.ts';
import { toast } from '#lib/toast.svelte.ts';
import { batch } from './batch.svelte.ts';

const stop = { id: 's1', version: 1, occurred_at: '2026-01-01T08:00:00+01:00' } as FuelStop;
const done = (version: number) => [{ id: 's1', outcome: 'done', version }] as BatchResult[];

beforeEach(() => {
	vi.stubGlobal('document', { activeElement: {} });
	vi.spyOn(api, 'deleteFuelStops').mockResolvedValue(done(2));
	vi.spyOn(api, 'restoreFuelStops').mockResolvedValue(done(3));
});
afterEach(() => {
	batch.ended = null;
	vi.unstubAllGlobals();
	vi.restoreAllMocks();
});

it('brings the stops back when "Undo" is tapped while the list still loads', async () => {
	const deleting = batch.delete('v', [stop]);
	await vi.waitFor(() => expect(toast.current?.action).toBeDefined());
	await vi.waitFor(() => expect(loaded).toBeDefined());
	const finishDelete = loaded;
	void toast.current?.action?.run();
	await vi.waitFor(() => expect(api.restoreFuelStops).toHaveBeenCalledOnce());
	expect(vi.mocked(api.restoreFuelStops).mock.calls[0]).toEqual(['v', [{ id: 's1', version: 2 }]]);
	await vi.waitFor(() => expect(loaded).not.toBe(finishDelete));
	loaded();
	finishDelete();
	await deleting;
	expect(batch.running).toBeNull();
});

it('and while the phone still leaves the mode for selecting', async () => {
	let left = () => {};
	batch.ended = () => new Promise<void>((done) => (left = done));
	const { stopHistory } = await import('./history.svelte.ts');
	stopHistory.vehicle = 'v';
	void batch.delete('v', [stop]);
	await vi.waitFor(() => expect(toast.current?.action).toBeDefined());
	void toast.current?.action?.run();
	await vi.waitFor(() => expect(api.restoreFuelStops).toHaveBeenCalledOnce());
	left();
	stopHistory.clear();
});
