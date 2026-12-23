import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, type FuelStop } from '#lib/api/client.ts';
import { findStop } from './find.ts';
import { stopHistory } from './history.svelte.ts';

const ids = (count: number) => Array.from({ length: count }, (_, i) => `s${i}`);
let stored: string[] = [];

beforeEach(() => {
	stopHistory.clear();
	vi.spyOn(api, 'fuelStopMonths').mockResolvedValue([]);
	vi.spyOn(api, 'fuelStops').mockImplementation(async (_, before = null) => {
		const from = before === null ? 0 : stored.indexOf(before) + 1;
		const page = stored.slice(from, from + 50);
		return {
			stops: page.map((id) => ({ id }) as FuelStop),
			next_cursor: from + 50 < stored.length ? page[49] : null,
			matching: { stop_count: 0, volume_l: '0', paid_total: '0.00', currency: 'CHF' },
			years: []
		};
	});
});
afterEach(() => vi.restoreAllMocks());

const shown = () => stopHistory.stops?.map((stop) => stop.id);

describe('the loaded history', () => {
	it('loads page by page and reloads as much as is shown', async () => {
		stored = ids(120);
		await stopHistory.open('me', 'v');
		expect(shown()).toEqual(ids(50));
		await stopHistory.more();
		await stopHistory.more();
		expect(shown()).toEqual(ids(120));
		expect(stopHistory.next).toBeNull();
		await stopHistory.more();
		expect(shown()).toHaveLength(120);

		stored = ['new', ...ids(120)];
		await stopHistory.refresh();
		expect(shown()).toEqual(stored);

		stopHistory.shorten();
		expect(shown()).toEqual(stored.slice(0, 50));
		await stopHistory.more();
		expect(shown()).toEqual(stored.slice(0, 100));
	});

	it('starts with one page when it is opened anew, also while it is loading again', async () => {
		stored = ids(120);
		await stopHistory.open('me', 'v');
		await stopHistory.more();
		await stopHistory.more();
		// Shortened right after the load has started, and when it already has the second page.
		for (const answers of [0, 2]) {
			const loading = stopHistory.refresh();
			await vi.waitFor(() =>
				expect(vi.mocked(api.fuelStops).mock.calls.length).toBeGreaterThanOrEqual(answers)
			);
			for (let turn = 0; turn < answers * 3; turn += 1) await Promise.resolve();
			stopHistory.shorten();
			await loading;
			expect(shown()).toEqual(ids(50));
			expect(stopHistory.next).toBe('s49');
			await stopHistory.more();
			await stopHistory.more();
			expect(shown()).toEqual(ids(120));
		}
	});

	it('never shows the rows of another vehicle or account', async () => {
		stored = ids(2);
		await stopHistory.open('me', 'v');
		expect(stopHistory.find('me', 's1')?.vehicle).toBe('v');
		expect(stopHistory.find('you', 's1')).toBeNull();
		stored = [];
		const opening = stopHistory.open('you', 'v');
		expect(stopHistory.stops).toBeNull();
		await opening;
		expect(shown()).toEqual([]);
	});

	it('drops an answer that was overtaken', async () => {
		stored = ['old'];
		const slow = stopHistory.open('me', 'v');
		stored = ['new'];
		const quick = stopHistory.open('me', 'w');
		await Promise.all([slow, quick]);
		expect(stopHistory.vehicle).toBe('w');
		expect(stopHistory.loading).toBe(false);
	});

	it('keeps the rows when loading again fails, and says so', async () => {
		stored = ids(3);
		await stopHistory.open('me', 'v');
		vi.spyOn(api, 'fuelStopMonths').mockRejectedValue(new ApiError({ kind: 'network' }));
		await stopHistory.refresh();
		expect(shown()).toEqual(ids(3));
		expect(stopHistory.failure).toEqual({ kind: 'network' });
		expect(stopHistory.loading).toBe(false);
	});
});

describe('findStop', () => {
	const missing = new ApiError({
		kind: 'problem',
		status: 404,
		code: 'not_found',
		requestId: null
	});
	const on = (vehicle: string) => async (asked: string, id: string) => {
		if (asked !== vehicle) throw missing;
		return { id } as FuelStop;
	};

	it('finds the stop on any vehicle', async () => {
		expect((await findStop('x', ['a', 'b', 'c'], on('a')))?.vehicle).toBe('a');
		expect((await findStop('x', ['a', 'b', 'c'], on('c')))?.vehicle).toBe('c');
	});
	it('says "gone" only when every vehicle answered', async () => {
		expect(await findStop('x', ['a', 'b'], on('z'))).toBeNull();
		expect(await findStop('x', [], on('z'))).toBeNull();
		const flaky = async (asked: string) => {
			throw asked === 'b' ? new ApiError({ kind: 'network' }) : missing;
		};
		await expect(findStop('x', ['a', 'b'], flaky)).rejects.toThrow('network');
	});

	it('starts a new filter with one page, and never shows the rows of another one', async () => {
		stored = ids(120);
		await stopHistory.open('me', 'v');
		await stopHistory.more();
		const asked = vi.mocked(api.fuelStops);
		stored = ids(60);
		await stopHistory.choose({ year: 2025, text: 'süd' });
		expect(shown()).toHaveLength(50);
		expect(asked).toHaveBeenLastCalledWith('v', null, { year: 2025, text: 'süd' }, undefined);
		// Another vehicle: the filter is what the page asks for.
		await stopHistory.open('me', 'w');
		expect(asked).toHaveBeenLastCalledWith('w', null, { year: 2025, text: 'süd' }, undefined);

		const failure = { kind: 'validation' as const, errors: [] };
		vi.spyOn(api, 'fuelStopMonths').mockRejectedValue(new ApiError(failure));
		await stopHistory.choose({ year: null, text: 'nord' });
		expect(stopHistory.stops).toBeNull();
		expect(stopHistory.failure).toEqual(failure);
	});

	it('drops the answer to a search that was overtaken', async () => {
		await stopHistory.open('me', 'v');
		stored = ['slow'];
		const slow = stopHistory.choose({ year: null, text: 'a' });
		stored = ['quick'];
		const quick = stopHistory.choose({ year: null, text: 'ab' });
		await Promise.all([slow, quick]);
		expect(shown()).toEqual(['quick']);
	});
});
