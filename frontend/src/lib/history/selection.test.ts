import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	api,
	ApiError,
	type BatchResult,
	type Cost,
	type Failure,
	type FuelStop,
	type HistoryMatching,
	type HistoryPage
} from '#lib/api/client.ts';
import type { Entry } from './entry.ts';
import { NO_FILTER } from './filter.ts';
import { stopHistory } from './history.svelte.ts';
import { daysText, doneText, reportOf } from './report.ts';
import { selection } from './selection.svelte.ts';
import {
	addResults,
	between,
	emptyOutcome,
	inParts,
	mayHaveArrived,
	newestFirst,
	sumsOf
} from './selection.ts';

const year = new Date().getFullYear();
const stop = (n: number, more: Partial<FuelStop> = {}): FuelStop =>
	({
		id: `s${n}`,
		version: 1,
		occurred_at: `${year}-01-${String(n).padStart(2, '0')}T08:00:00+01:00`,
		local_date: `${year}-01-${String(n).padStart(2, '0')}`,
		odometer_km: '80932',
		volume_l: '40.1',
		paid_total_vehicle: '70.10',
		currency: 'CHF',
		...more
	}) as FuelStop;
const stops = (count: number) => Array.from({ length: count }, (_, i) => stop(count - i));
const cost = (n: number, more: Partial<Cost> = {}): Cost =>
	({
		id: `c${n}`,
		version: 1,
		occurred_at: `${year}-01-${String(n).padStart(2, '0')}T09:00:00+01:00`,
		local_date: `${year}-01-${String(n).padStart(2, '0')}`,
		category: 'service',
		amount: '30.05',
		amount_vehicle: '30.05',
		currency: 'CHF',
		...more
	}) as Cost;
const ids = (found: readonly Entry[]) => found.map(({ id }) => id);
const done = ({ id, version }: Entry) =>
	({ id, outcome: 'done', version: version + 1 }) as BatchResult;
const fails = (failure: Failure) => Promise.reject(new ApiError(failure));

describe('what is selected', () => {
	it('adds up exactly, in the currency of the vehicle', () => {
		expect(sumsOf([], 'CHF')).toMatchObject({ count: 0, converted: [] });
		const sums = sumsOf(
			[
				stop(1, { volume_l: '0.1' }),
				stop(2, { volume_l: '0.2', currency: 'EUR', paid_total_vehicle: '0.20' }),
				stop(3, { volume_l: '43.005', currency: 'CZK' }),
				stop(4, { volume_l: '1', currency: 'EUR' })
			],
			'CHF'
		);
		expect(sums).toEqual({
			count: 4,
			costs: 0,
			litres: '44.305',
			paid: '210.50',
			converted: ['CZK', 'EUR']
		});
		// A cost adds money, no litres; without an amount it adds nothing.
		const bare = cost(3, { amount: null, amount_vehicle: null, currency: null });
		expect(sumsOf([stop(1), cost(2), bare], 'CHF')).toEqual({
			count: 3,
			costs: 2,
			litres: '40.1',
			paid: '100.15',
			converted: []
		});
	});

	it('takes a range in both directions, and the row alone without a start', () => {
		const rows = stops(5);
		expect(ids(between(rows, 's4', 's2'))).toEqual(['s4', 's3', 's2']);
		expect(ids(between(rows, 's2', 's4'))).toEqual(['s4', 's3', 's2']);
		expect(ids(between(rows, 'gone', 's2'))).toEqual(['s2']);
		expect(between(rows, 's2', 'gone')).toEqual([]);
	});

	it('goes from the newest to the oldest, whatever the offset', () => {
		const night = stop(3, { id: 'x', occurred_at: `${year}-01-03T08:30:00+02:00` });
		expect(ids(newestFirst([stop(1), night, stop(4), stop(3)]))).toEqual(['s4', 's3', 'x', 's1']);
	});
});

describe('the selection', () => {
	beforeEach(() => stopHistory.clear());
	afterEach(() => vi.restoreAllMocks());
	const matching = (stop_count: number): HistoryMatching => ({
		stop_count,
		cost_count: 0,
		volume_l: '0',
		fuel_total: '0',
		other_total: '0',
		total: '0',
		currency: 'CHF'
	});
	const pageOf = (found: FuelStop[], count: number, next: string | null): HistoryPage => ({
		entries: found.map((fuel_stop) => ({ kind: 'fuel_stop', fuel_stop })),
		next_cursor: next,
		has_costs: false,
		matching: matching(count),
		years: []
	});

	it('ticks rows and ranges, and the box in the head all or none', () => {
		const rows = stops(6);
		selection.toggle(rows, rows[1], false);
		selection.toggle(rows, rows[3], true);
		expect(ids(selection.entries)).toEqual(['s5', 's4', 's3']);
		selection.toggle(rows, rows[2], true);
		expect(ids(selection.entries)).toEqual(['s5']);
		selection.toggleLoaded(rows);
		expect(selection.size).toBe(6);
		selection.toggleLoaded(rows);
		expect(selection.size).toBe(0);
	});

	it('keeps the version that was seen, and ends with another filter', async () => {
		const rows = stops(2);
		selection.toggle(rows, rows[0], false);
		vi.spyOn(api, 'historyMonths').mockResolvedValue([]);
		vi.spyOn(api, 'history').mockResolvedValue(pageOf([stop(2, { version: 7 })], 1, null));
		await stopHistory.open('me', 'v');
		// Opened for the first time: another vehicle.
		expect(selection.size).toBe(0);
		selection.toggle(rows, rows[0], false);
		await stopHistory.refresh();
		expect(selection.entries[0].version).toBe(1);
		await stopHistory.choose(NO_FILTER);
		expect(selection.size).toBe(1);
		await stopHistory.choose({ ...NO_FILTER, year: 2020 });
		expect(selection.size).toBe(0);
	});

	it('loads what matches page by page; stopped, it adds nothing', async () => {
		const all = stops(9);
		const load = vi.spyOn(api, 'history').mockImplementation(async (_, _kind, before) => {
			const from = all.findIndex(({ id }) => id === before) + 1;
			const next = from + 3 < all.length ? all[from + 2].id : null;
			return pageOf(all.slice(from, from + 3), 9, next);
		});
		selection.toggleLoaded(all.slice(0, 2));
		await selection.selectAll('v', 'all', NO_FILTER, all[1].id, 9);
		expect(selection.size).toBe(9);
		expect(selection.whole).toBe(true);
		expect(load).toHaveBeenCalledTimes(3);
		expect(load.mock.calls[0]).toEqual(['v', 'all', 's8', NO_FILTER, 200]);
		selection.toggle(all, all[0], false);
		expect(selection.whole).toBe(false);

		selection.clear();
		selection.toggleLoaded(all.slice(0, 2));
		const loading = selection.selectAll('v', 'all', NO_FILTER, all[1].id, 9);
		selection.stop();
		await loading;
		expect(selection.size).toBe(2);
		expect(selection.loading).toBeNull();

		await selection.selectAll('v', 'all', NO_FILTER, all[1].id, 5001);
		expect(selection.failure).toBe('too_many');
	});
});

describe('sending in parts', () => {
	it('adds the answers up and sends every stop once', async () => {
		const outcome = emptyOutcome('delete');
		const sent: string[][] = [];
		const progress: number[] = [];
		const all = stops(5);
		await inParts(
			all,
			outcome,
			async (part) => {
				sent.push(ids(part));
				return part.map(done);
			},
			(count) => progress.push(count),
			new Map(),
			2
		);
		expect(sent).toEqual([['s5', 's4'], ['s3', 's2'], ['s1']]);
		expect(progress).toEqual([2, 4, 5]);
		expect(outcome.done.map(({ version }) => version)).toEqual([2, 2, 2, 2, 2]);
	});

	it('sends stops and costs apart, and tells what became of each when one of the requests fails', async () => {
		const outcome = emptyOutcome('delete');
		const sent: string[][] = [];
		await inParts([cost(5), stop(4), cost(3), stop(2)], outcome, async (part) => {
			sent.push(ids(part));
			return sent.length === 1
				? part.map(done)
				: fails({ kind: 'problem', status: 500, code: 'internal', requestId: null });
		});
		expect(sent).toEqual([
			['s4', 's2'],
			['c5', 'c3']
		]);
		const report = reportOf(outcome);
		expect(report?.title).toBe('2 von 4 Einträgen gelöscht');
		expect(report?.lines.map(({ title }) => title)).toEqual(['2 gelöscht', '2 nicht bearbeitet']);
		expect(report?.lines[1].text).toMatch(/5\. Jan.* \(Service\) und .*3\. Jan.* \(Service\)/);
	});

	it('ends at the first failure: not known without an answer, not done when it was refused', async () => {
		const run = async (failure: Failure) => {
			const outcome = emptyOutcome('delete');
			const send = vi
				.fn()
				.mockImplementationOnce(async (part: Entry[]) => part.map(done))
				.mockImplementation(() => fails(failure));
			await inParts(stops(5), outcome, send, undefined, undefined, 2);
			expect(send).toHaveBeenCalledTimes(2);
			return [outcome.done.length, ids(outcome.unknown), ids(outcome.undone)];
		};
		expect(await run({ kind: 'network' })).toEqual([2, ['s3', 's2'], ['s1']]);
		expect(await run({ kind: 'retry', status: 429, code: 'busy', seconds: 3 })).toEqual([
			2,
			[],
			['s3', 's2', 's1']
		]);
		const proxy = { kind: 'problem', status: 502, code: '', requestId: null } as const;
		expect(mayHaveArrived(proxy)).toBe(true);
		expect(mayHaveArrived({ ...proxy, status: 500, code: 'internal' })).toBe(false);
	});

	it('knows a deletion again whose answer was lost, and nobody else’s', () => {
		const outcome = emptyOutcome('delete');
		const part = [stop(3), stop(2, { version: 4 }), stop(1)];
		addResults(
			outcome,
			part,
			part.map(({ id }) => ({ id, outcome: 'skipped', code: 'gone' }) as BatchResult),
			new Map([
				['s3', 1],
				['s2', 3]
			])
		);
		expect(outcome.done).toEqual([{ entry: part[0], version: 2 }]);
		expect(ids(outcome.gone)).toEqual(['s2', 's1']);
	});
});

describe('the report', () => {
	it('is one line when all is done', () => {
		const all = emptyOutcome('delete', [{ entry: stop(1), version: 2 }]);
		expect(reportOf(all)).toBeNull();
		expect(doneText(all)).toBe('1 Tankstopp gelöscht.');
		all.done.push({ entry: stop(2), version: 2 });
		expect(doneText(all)).toBe('2 Tankstopps gelöscht.');
		all.done.push({ entry: cost(3), version: 2 });
		expect(doneText(all)).toBe('3 Einträge gelöscht.');
	});

	it('has a line with its word, reason and way out for every outcome', () => {
		const outcome = emptyOutcome('delete', [{ entry: stop(9), version: 2 }]);
		outcome.changed.push(stop(8), stop(7));
		outcome.gone.push(stop(6));
		const [undo, anyway] = [vi.fn(), vi.fn()];
		const report = reportOf(outcome, { undo, anyway });
		expect(report?.title).toBe('1 von 4 Tankstopps gelöscht');
		expect(report?.lines.map(({ icon, title, action }) => [icon, title, action?.label])).toEqual([
			['check', '1 gelöscht', 'Rückgängig'],
			['skip', '2 übersprungen', 'Trotzdem löschen (2)'],
			['skip', '1 übersprungen', undefined]
		]);
		expect(report?.lines[1].text).toMatch(/8\. Jan.* und .*7\. Jan.*nachdem du sie ausgewählt/);
	});

	it('tells why a stop stays deleted, and what an interruption leaves behind', () => {
		const back = emptyOutcome('restore');
		back.refused.push({ entry: stop(1), code: 'odometer_out_of_order', neighbours: null });
		expect(reportOf(back)?.title).toBe('Kein Tankstopp wiederhergestellt');
		expect(reportOf(back)?.lines[0].text).toMatch(/80.932 km\) passt nicht mehr.*bleibt gelöscht/);

		const cut = emptyOutcome('delete', [{ entry: stop(9), version: 2 }]);
		cut.unknown.push(stop(8));
		cut.undone.push(stop(7));
		cut.failure = { kind: 'network' };
		cut.unmarked = true;
		const lines = reportOf(cut)?.lines ?? [];
		expect(lines.map(({ title }) => title)).toEqual([
			'1 gelöscht',
			'1 unklar',
			'1 nicht bearbeitet'
		]);
		expect(lines[1].text).toContain('weiß Gefuel nicht');
		expect(lines[2].text).toMatch(/bleibt ausgewählt.*Verbrauch zu tief/);
	});

	it('names a few days and counts the others, with the year when it is another one', () => {
		expect(daysText(stops(5)).match(/Jan/g)).toHaveLength(5);
		expect(daysText(stops(12))).toMatch(/12\. Jan.*9\. Jan.* und 8 weitere$/);
		expect(daysText([stop(1, { local_date: '2019-01-01' })])).toMatch(/2019$/);
	});
});
