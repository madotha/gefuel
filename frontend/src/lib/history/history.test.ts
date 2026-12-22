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
			next_cursor: from + 50 < stored.length ? page[49] : null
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
});
