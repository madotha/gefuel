import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, type FuelStop } from '#lib/api/client.ts';
import { NO_FILTER } from './filter.ts';
import { findEntry } from './find.ts';
import { stopHistory } from './history.svelte.ts';

const ids = (count: number) => Array.from({ length: count }, (_, i) => `s${i}`);
let stored: string[] = [];
let hasCosts = false;

beforeEach(() => {
	hasCosts = false;
	stopHistory.clear();
	vi.spyOn(api, 'historyMonths').mockResolvedValue([]);
	vi.spyOn(api, 'history').mockImplementation(async (_, kind, before = null) => {
		const all = kind === 'costs' ? [] : stored;
		const from = before === null ? 0 : all.indexOf(before.replace('fuel_stop.', '')) + 1;
		const page = all.slice(from, from + 50);
		return {
			entries: page.map((id) => ({ kind: 'fuel_stop', fuel_stop: { id } as FuelStop })),
			next_cursor: from + 50 < all.length ? `fuel_stop.${page[49]}` : null,
			has_costs: hasCosts,
			matching: {
				stop_count: 0,
				cost_count: 0,
				volume_l: '0',
				fuel_total: '0.00',
				other_total: '0.00',
				total: '0.00',
				currency: 'CHF'
			},
			years: []
		};
	});
});
afterEach(() => vi.restoreAllMocks());

const shown = () => stopHistory.entries?.map((stop) => stop.id);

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
				expect(vi.mocked(api.history).mock.calls.length).toBeGreaterThanOrEqual(answers)
			);
			for (let turn = 0; turn < answers * 3; turn += 1) await Promise.resolve();
			stopHistory.shorten();
			await loading;
			expect(shown()).toEqual(ids(50));
			expect(stopHistory.next).toBe('fuel_stop.s49');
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
		expect(stopHistory.entries).toBeNull();
		await opening;
		expect(shown()).toEqual([]);
	});

	it('remembers fuel or costs, and shows everything for a vehicle without costs', async () => {
		stored = ids(3);
		hasCosts = true;
		await stopHistory.open('me', 'v');
		expect([stopHistory.kind, stopHistory.mixed]).toEqual(['all', true]);
		await stopHistory.show('fuel');
		expect([stopHistory.kind, stopHistory.mixed]).toEqual(['fuel', false]);
		await stopHistory.show('costs');
		expect(shown()).toEqual([]);
		// Another vehicle has none: there is no choice, so nothing may be missing.
		hasCosts = false;
		await stopHistory.open('me', 'w');
		expect([stopHistory.kind, stopHistory.mixed]).toEqual(['all', false]);
		expect(shown()).toEqual(ids(3));
		await stopHistory.show('all');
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
		vi.spyOn(api, 'historyMonths').mockRejectedValue(new ApiError({ kind: 'network' }));
		await stopHistory.refresh();
		expect(shown()).toEqual(ids(3));
		expect(stopHistory.failure).toEqual({ kind: 'network' });
		expect(stopHistory.loading).toBe(false);

		// Said until there is an answer: a message that goes and comes with every attempt moves the list.
		const again = stopHistory.refresh();
		expect(stopHistory.failure).toEqual({ kind: 'network' });
		await again;
		vi.mocked(api.historyMonths).mockResolvedValue([]);
		await stopHistory.refresh();
		expect(stopHistory.failure).toBeNull();
	});

	it('older ones that could not be loaded are told apart: that failure belongs to the end of the list', async () => {
		stored = ids(60);
		await stopHistory.open('me', 'v');
		vi.mocked(api.history).mockRejectedValueOnce(new ApiError({ kind: 'network' }));
		await stopHistory.more();
		expect([stopHistory.failure, stopHistory.older]).toEqual([null, { kind: 'network' }]);
		expect(shown()).toEqual(ids(50));
		await stopHistory.more();
		expect(shown()).toEqual(ids(60));
		expect(stopHistory.older).toBeNull();
	});
});

describe('findEntry', () => {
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
		expect((await findEntry('x', ['a', 'b', 'c'], on('a')))?.vehicle).toBe('a');
		expect((await findEntry('x', ['a', 'b', 'c'], on('c')))?.vehicle).toBe('c');
	});
	it('says "gone" only when every vehicle answered', async () => {
		expect(await findEntry('x', ['a', 'b'], on('z'))).toBeNull();
		expect(await findEntry('x', [], on('z'))).toBeNull();
		const flaky = async (asked: string) => {
			throw asked === 'b' ? new ApiError({ kind: 'network' }) : missing;
		};
		await expect(findEntry('x', ['a', 'b'], flaky)).rejects.toThrow('network');
	});

	it('starts a new filter with one page, and never shows the rows of another one', async () => {
		stored = ids(120);
		await stopHistory.open('me', 'v');
		await stopHistory.more();
		const asked = vi.mocked(api.history);
		stored = ids(60);
		await stopHistory.choose({ ...NO_FILTER, year: 2025, text: 'süd' });
		expect(shown()).toHaveLength(50);
		expect(asked).toHaveBeenLastCalledWith(
			'v',
			'all',
			null,
			{ year: 2025, text: 'süd', station: null },
			undefined
		);
		// Another vehicle: the filter is what the page asks for.
		await stopHistory.open('me', 'w');
		expect(asked).toHaveBeenLastCalledWith(
			'w',
			'all',
			null,
			{ year: 2025, text: 'süd', station: null },
			undefined
		);

		const failure = { kind: 'validation' as const, errors: [] };
		vi.spyOn(api, 'historyMonths').mockRejectedValue(new ApiError(failure));
		await stopHistory.choose({ ...NO_FILTER, year: null, text: 'nord' });
		expect(stopHistory.entries).toBeNull();
		expect(stopHistory.failure).toEqual(failure);
	});

	it('asks for fuel stops only at a station, and keeps the choice of the person', async () => {
		hasCosts = true;
		stored = ids(3);
		await stopHistory.open('me', 'v');
		await stopHistory.show('costs');
		await stopHistory.choose({ ...NO_FILTER, station: 's1' });
		expect(stopHistory.kind).toBe('fuel');
		expect(shown()).toEqual(stored);
		await stopHistory.choose(NO_FILTER);
		expect(stopHistory.kind).toBe('costs');
		await stopHistory.show('all');
	});

	it('drops the answer to a search that was overtaken', async () => {
		await stopHistory.open('me', 'v');
		stored = ['slow'];
		const slow = stopHistory.choose({ ...NO_FILTER, year: null, text: 'a' });
		stored = ['quick'];
		const quick = stopHistory.choose({ ...NO_FILTER, year: null, text: 'ab' });
		await Promise.all([slow, quick]);
		expect(shown()).toEqual(['quick']);
	});
});
