import { describe, expect, it } from 'vitest';
import type { FuelStop } from '#lib/api/client.ts';
import { checkOdometerOrder, dec } from '#lib/calc/index.ts';
import { stop as stored } from '#lib/stops/samples.ts';
import {
	checkRows,
	isOpen,
	matchColumns,
	openSheet,
	rowIds,
	setUse,
	stopsToImport,
	type Answers,
	type CheckedRows,
	type FieldKey,
	type ImportRow,
	type RowChange,
	type Target
} from './index.ts';
import { doubtKey } from './doubt.ts';
import { readTables } from './read.ts';
import { table, xlsx, type Value } from './samples.ts';

interface Options {
	answers?: Answers;
	changes?: Record<number, RowChange>;
	target?: Partial<Target>;
	vehicle?: Partial<Target['vehicle']>;
}

/** Rows below a header whose columns are given, not guessed: matching has its own tests. */
function check(uses: (FieldKey | 'note_line' | 'off')[], rows: Value[][], options: Options = {}) {
	const sheet = openSheet(table([uses.map((_, i) => `Spalte ${i}`), ...rows]), 0);
	let match = matchColumns(sheet);
	for (const { index } of sheet.columns) match = setUse(match, index, 'off');
	for (const { index } of sheet.columns) match = setUse(match, index, uses[index]);
	return checkRows(sheet, match, importOptions(options));
}

const importOptions = ({ answers = {}, changes = {}, target = {}, vehicle = {} }: Options) => ({
	answers,
	changes: new Map(Object.entries(changes).map(([row, change]) => [Number(row), change])),
	target: {
		stops: [],
		stations: [],
		now: new Date(2026, 11, 20),
		vehicle: {
			currency: 'CHF',
			fuel_type: 'petrol' as const,
			vehicle_kind: 'motorbike' as const,
			...vehicle
		},
		...target
	},
	idOf: rowIds()
});

const codes = (row: ImportRow) => row.doubts.map((doubt) => doubtKey(doubt).replace(/:$/, ''));
const all = ({ rows }: CheckedRows) => rows.map(codes);
const USUAL: FieldKey[] = ['date', 'odometer', 'volume', 'price_per_l', 'paid', 'note'];
const amounts = ({ stop }: ImportRow) =>
	stop && {
		price: stop.pump_price_per_l,
		total: stop.pump_total,
		coupon: stop.coupon_per_l,
		paid: stop.paid_total
	};

describe('which rows are stops', () => {
	const stops: Value[][] = [
		['2026-01-04', 5000, '-', '-', '-', 'Tank war voll'],
		['2026-01-17', 5262, 11, 2, 22, '-'],
		['2026-02-02', 5520, 12, 2, 24, '-']
	];

	it('names the start row and the lines below the table instead of asking about them', () => {
		const { rows, left, start } = check(USUAL, [
			...stops,
			[],
			['Mittel', null, 11.5, 2, 23],
			['Total', 520, 23, null, 46],
			['Saison 2026', null, 23, null, 46],
			['* geschätzt']
		]);
		expect(rows.map(({ row }) => row)).toEqual([2, 3]);
		expect(left).toEqual([
			{ row: 1, reason: 'start' },
			{ row: 4, reason: 'empty' },
			{ row: 5, reason: 'total' },
			{ row: 6, reason: 'total' },
			{ row: 7, reason: 'total' },
			{ row: 8, reason: 'text' }
		]);
		expect(start).toEqual({
			row: 1,
			date: '2026-01-04',
			odometer_km: '5000',
			note: 'Tank war voll',
			tankFull: true
		});
	});

	it.each([
		['Tank nicht voll', false],
		['vollgetankt übernommen', true],
		['halb voll', false],
		['-', false]
	])('the note "%s" of the start row suggests a full tank: %s', (note, expected) => {
		const { start } = check(USUAL, [
			['2026-01-04', 5000, null, null, null, note],
			...stops.slice(1)
		]);
		expect(start?.tankFull).toBe(expected);
	});

	it('asks about a day that was meant as one, and about a row with a reading between stops', () => {
		const result = check(USUAL, [
			stops[1],
			['31.02.2026', 5400, 11, 2, 22],
			['Ferien', 5450, 11, 2, 22],
			[null, 5500, 11, 2, 22],
			stops[2],
			['30.02.2026', null, 11, 2, 22]
		]);
		expect(all(result).map(([first]) => first)).toEqual([
			undefined,
			'unreadable:date',
			'unreadable:date',
			'missing:date',
			undefined,
			'unreadable:date'
		]);
	});

	it('asks about a last row whose day was forgotten', () => {
		const result = check(USUAL, [stops[1], stops[2], [null, 5800, 11, 2, 22]]);
		expect(codes(result.rows[2])).toContain('missing:date');
	});

	it('asks about a later row without litres', () => {
		const result = check(USUAL, [...stops, ['2026-03-01', 5800, '-', '-', '-']]);
		expect(codes(result.rows[2])).toEqual(['missing:price_per_l', 'missing:volume']);
		expect(result.rows[2].stop).toBeNull();
	});
});

describe('times', () => {
	const times = (rows: Value[][], answers?: Answers) =>
		check(['date', 'time', 'volume', 'price_per_l'], rows, { answers }).rows.map(({ values }) =>
			values.occurred_at.slice(5)
		);

	it('starts at noon, a minute later for each further row of the day', () => {
		const rows: Value[][] = [
			['2026-01-04', null, 10, 2],
			['2026-01-04', '7:05', 11, 2],
			['2026-01-04', null, 12, 2],
			['2026-01-05', null, 10, 2]
		];
		expect(times(rows)).toEqual(['01-04T12:00', '01-04T07:05', '01-04T12:01', '01-05T12:00']);
		expect(times(rows, { time: '18:30' })[0]).toBe('01-04T18:30');
	});

	it('counts from below in a sheet with the newest row first', () => {
		expect(
			times([
				['2026-01-05', null, 10, 2],
				['2026-01-04', null, 11, 2],
				['2026-01-04', null, 12, 2]
			])
		).toEqual(['01-05T12:00', '01-04T12:01', '01-04T12:00']);
	});

	it('refuses a day in the future', () => {
		const result = check(USUAL, [['2027-01-04', 5000, 10, 2, 20]]);
		expect(all(result)).toEqual([['future:date']]);
	});
});

describe('from the columns to the amounts', () => {
	const one = (uses: FieldKey[], row: Value[], options?: Options) =>
		check(['date', 'odometer', ...uses], [['2026-01-17', 5262, ...row]], options).rows[0];

	it.each<[string, FieldKey[], Value[], ReturnType<typeof amounts>]>([
		[
			'a price per litre',
			['volume', 'price_per_l'],
			[10, 1.859],
			{ price: '1.859', total: null, coupon: null, paid: null }
		],
		[
			'a paid amount that is the calculated one',
			['volume', 'price_per_l', 'coupon_per_l', 'paid'],
			[10, 1.859, 0.05, 18.09],
			{ price: '1.859', total: null, coupon: '0.05', paid: null }
		],
		[
			'a paid amount that is rounded',
			['volume', 'price_per_l', 'coupon_per_l', 'paid'],
			[10, 1.859, 0.05, 18.05],
			{ price: '1.859', total: null, coupon: '0.05', paid: '18.05' }
		],
		[
			'a discount of 0',
			['volume', 'price_per_l', 'coupon_per_l'],
			[10, 1.859, 0],
			{ price: '1.859', total: null, coupon: null, paid: null }
		],
		[
			'the total at the pump',
			['volume', 'pump_total', 'coupon_per_l'],
			[10, 18.6, 0.05],
			{ price: null, total: '18.6', coupon: '0.05', paid: null }
		],
		[
			'only the amount after the discount',
			['volume', 'paid', 'coupon_per_l'],
			[10, 18.1, 0.05],
			{ price: null, total: '18.60', coupon: '0.05', paid: null }
		],
		[
			'the calculated and the paid amount after the discount',
			['volume', 'effective', 'paid', 'coupon_per_l'],
			[10, 18.09, 18.05, 0.05],
			{ price: null, total: '18.59', coupon: '0.05', paid: '18.05' }
		],
		[
			'the discount as an amount',
			['volume', 'pump_total', 'coupon_total', 'paid'],
			[10, 18.6, 2, 16.6],
			{ price: null, total: '18.6', coupon: null, paid: '16.6' }
		],
		[
			'the noise of floating point',
			['volume', 'price_per_l'],
			[10.000000000000002, 1.8590000000000002],
			{ price: '1.859', total: null, coupon: null, paid: null }
		],
		[
			'an amount that is a formula with many decimals',
			['volume', 'price_per_l', 'coupon_per_l', 'paid'],
			[11.37, 1.859, 0.05, 11.37 * 1.809],
			{ price: '1.859', total: null, coupon: '0.05', paid: null }
		]
	])('%s', (_, uses, row, expected) => {
		const read = one(uses, row);
		expect(amounts(read)).toEqual(expected);
		expect(codes(read)).toEqual([]);
	});

	it.each<[string, FieldKey[], Value[], string[]]>([
		['up to one step of the till below', ['volume', 'price_per_l', 'paid'], [10, 2, 19.95], []],
		[
			'more than that below',
			['volume', 'price_per_l', 'paid'],
			[10, 2, 19.94],
			['paid_below:paid']
		],
		['a little above', ['volume', 'price_per_l', 'paid'], [10, 2, 20.5], []],
		['one franc above', ['volume', 'price_per_l', 'paid'], [10, 2, 21], ['warning:paid']],
		[
			'more decimals than the field',
			['volume', 'price_per_l'],
			[10, 1.8594],
			['decimals:price_per_l']
		],
		['a text as litres', ['volume', 'price_per_l'], ['viel', 2], ['unreadable:volume']],
		['a formula without a result', ['volume', 'price_per_l'], [undefined, 2], ['no_result:volume']],
		['no price at all', ['volume'], [10], ['missing:price_per_l']],
		['litres below zero', ['volume', 'price_per_l'], [-10, 2], ['unreadable:volume']],
		[
			'a discount above the price',
			['volume', 'price_per_l', 'coupon_per_l'],
			[10, 2, 3],
			['out_of_range:coupon_per_l']
		],
		[
			'an unknown currency',
			['volume', 'price_per_l', 'currency'],
			[10, 2, 'Taler'],
			['unknown_currency:currency']
		],
		[
			'a long station',
			['volume', 'price_per_l', 'station'],
			[10, 2, 'x'.repeat(101)],
			['too_long:station']
		]
	])('asks about %s: %j', (_, uses, row, expected) => {
		const read = one(uses, row);
		expect(codes(read)).toEqual(expected);
		// Yellow ones may stay, red ones block the row.
		expect(read.stop === null).toBe(isOpen(read));
	});

	it('uses what the person typed instead, and leaves out what they skipped', () => {
		const rows: Value[][] = [['2026-01-17', 5262, 'viel', 2]];
		const uses: FieldKey[] = ['date', 'odometer', 'volume', 'price_per_l'];
		const typed = check(uses, rows, { changes: { 1: { values: { volume: '10,5' } } } });
		expect(stopsToImport(typed.rows)).toMatchObject([{ row: 1, stop: { volume_l: '10.5' } }]);
		const skipped = check(uses, rows, { changes: { 1: { skip: true } } });
		expect(isOpen(skipped.rows[0])).toBe(false);
		expect(stopsToImport(skipped.rows)).toEqual([]);
	});

	it('takes the marks for a full tank as the column means them', () => {
		const full = (use: FieldKey, marks: Value[]) =>
			check(
				['date', 'volume', 'price_per_l', use],
				marks.map((mark, i) => [`2026-01-1${i}`, 10, 2, mark])
			).rows.map(({ values, doubts }) =>
				doubts.some(({ field }) => field === 'full_tank') ? null : values.is_full
			);
		expect(full('full_tank', ['x', null])).toEqual([true, false]);
		expect(full('full_tank', ['nein', null])).toEqual([false, true]);
		expect(full('partial_fill', ['x', null])).toEqual([false, true]);
		expect(full('full_tank', ['ja', 'nein', null])).toEqual([true, false, null]);
	});

	it('takes the place of the one station of that name, and adds other columns to the note', () => {
		const station = {
			name: 'Dorf',
			lat: '47.1',
			lon: '8.1',
			osm_id: 'node/1',
			visits: 1,
			last_stop_id: 'a-stop',
			last_visit: '2026-01-01',
			last_price_per_l: '1.740',
			last_currency: 'CHF'
		};
		const read = (stations: Target['stations']) =>
			check(
				['date', 'volume', 'price_per_l', 'station', 'note', 'note_line'],
				[['2026-01-17', 10, 2, 'dorf', 'Regen', 'neu']],
				{ target: { stations } }
			).rows[0].stop;
		expect(read([station])).toMatchObject({
			station_name: 'dorf',
			station_lat: '47.1',
			station_osm_id: 'node/1',
			note: 'Regen\nSpalte 5: neu'
		});
		expect(read([station, { ...station, lat: '46' }])).toMatchObject({ station_lat: null });
	});

	it('says that a reading is unknown, and adds it up only when told to', () => {
		const uses: FieldKey[] = ['date', 'odometer', 'trip_a', 'volume', 'price_per_l'];
		const rows: Value[][] = [
			['2026-01-04', 5000, 200, 10, 2],
			['2026-01-17', null, 262.5, 10, 2],
			['2026-01-20', null, null, 10, 2],
			['2026-01-24', null, 200, 10, 2]
		];
		const plain = check(uses, rows);
		expect(codes(plain.rows[1])).toEqual(['odometer_unknown:odometer']);
		expect(isOpen(plain.rows[1])).toBe(false);
		const added = check(uses, rows, { answers: { addUpNote: 'Zusammengezählt' } });
		expect(added.rows[1].stop).toMatchObject({ odometer_km: '5262.5', note: 'Zusammengezählt' });
		// From here on nobody knows.
		expect(added.rows.slice(2).map(({ stop }) => stop?.odometer_km)).toEqual([null, null]);
	});
});

describe('a stop abroad', () => {
	const note = 'Ferien, 1,749 EUR/L';
	const row = ['2026-01-17', 5262, 12.5, 1.6432187, 20.55, note];
	const read = (change?: RowChange) =>
		check(USUAL, [row], { changes: change ? { 1: change } : {} }).rows[0];

	it('is one doubt, with the price of the note as a suggestion', () => {
		const { doubts } = read();
		expect(doubts).toHaveLength(1);
		expect(doubts[0]).toMatchObject({
			code: 'other_currency',
			severity: 'look',
			actions: ['choose_currency', 'keep_currency', 'skip'],
			values: { note, currency: 'EUR', price_per_l: '1.749' }
		});
	});

	it('"it was CHF" keeps the converted price, rounded, without a second doubt', () => {
		const kept = read({ accepted: ['other_currency:'] });
		expect(kept.doubts.map(({ code, settled }) => [code, settled])).toEqual([
			['other_currency', true]
		]);
		expect(kept.stop).toMatchObject({
			currency: 'CHF',
			pump_price_per_l: '1.643',
			paid_total: '20.55'
		});
	});

	it('the chosen currency keeps the amount paid to the cent and gives the rate', () => {
		const chosen = read({ foreign: { currency: 'EUR', price_per_l: '1,749' } });
		expect(chosen.doubts).toEqual([]);
		// 12.5 L x 1.749 = 21.86 EUR for CHF 20.55
		expect(chosen.stop).toMatchObject({
			currency: 'EUR',
			pump_price_per_l: '1.749',
			paid_entry: 'calculated',
			fx_rate: '0.94007319'
		});
		expect(chosen.shown).toMatchObject({ paid_total: '21.86', paid_total_vehicle: '20.55' });
	});

	it('does not ask when the note names the currency of the row or of the vehicle', () => {
		const quiet = check(
			[...USUAL, 'currency'],
			[
				['2026-01-17', 5262, 10, 1.7, 17, note, 'EUR'],
				['2026-01-19', 5500, 10, 1.7, 17, '17 CHF in bar', null]
			]
		);
		expect(all(quiet)).toEqual([[], []]);
		expect(quiet.rows[0].stop?.currency).toBe('EUR');
	});
});

describe('beside the other stops', () => {
	/** Eight usual stops: 250 km and 10 litres each. */
	const usual = (changed: Record<number, Value[]> = {}): Value[][] =>
		Array.from(
			{ length: 8 },
			(_, i) => changed[i] ?? [`2026-0${i + 1}-10`, 5000 + 250 * i, 10, 2, 20]
		);
	const existing = (more: Partial<FuelStop>): FuelStop =>
		stored({
			volume_l: '10',
			pump_total: '20.00',
			pump_price_per_l: '2.000',
			paid_total: '20.00',
			...more
		});

	it('is silent about a usual sheet', () => {
		expect(all(check(USUAL, usual())).flat()).toEqual([]);
	});

	it('asks whether a stop is missing where litres are, until it is marked', () => {
		const rows = usual({ 7: ['2026-08-10', 7200, 10, 2, 20] });
		const [doubt] = check(USUAL, rows).rows[7].doubts;
		expect(doubt).toMatchObject({ code: 'gap', gap: { kind: 'consumption' } });
		expect(doubt.actions).toContain('missed_previous');
		const marked = check(USUAL, rows, { changes: { 8: { missedPrevious: true } } });
		expect(codes(marked.rows[7])).toEqual([]);
		expect(marked.rows[7].stop?.missed_previous).toBe(true);
	});

	it('compares trip A with the odometer', () => {
		const uses: FieldKey[] = ['date', 'odometer', 'trip_a', 'volume', 'price_per_l'];
		const trip = (km: number) =>
			codes(
				check(uses, [
					['2026-01-10', 5000, 250, 10, 2],
					['2026-02-10', 5250, km, 10, 2]
				]).rows[1]
			);
		expect(trip(248)).toEqual([]);
		expect(trip(247)).toEqual(['trip:trip_a']);
	});

	it('keeps a yellow doubt settled, and a red one open', () => {
		const rows = usual({ 3: ['2026-04-10', 5750, 10, 3, 30], 5: ['2026-06-10', 5000, 10, 2, 20] });
		const accepted = ['warning:price', 'odometer_order:odometer'];
		const result = check(USUAL, rows, { changes: { 4: { accepted }, 6: { accepted } } });
		expect(result.rows[3].doubts).toMatchObject([{ settled: true, warning: { kind: 'price' } }]);
		expect(result.rows.filter(isOpen).map(({ row }) => row)).toContain(6);
	});

	it('names only the wrong reading, and asks about what hangs on it once it is settled', () => {
		const uses: FieldKey[] = ['date', 'odometer', 'trip_a', 'volume', 'price_per_l'];
		// Row 6 is typed wrong. The litres of rows 5 and 9 are odd whatever the readings say.
		const rows = Array.from({ length: 10 }, (_, i): Value[] => [
			`2026-${String(i + 1).padStart(2, '0')}-10`,
			i === 5 ? 720 : 5000 + 400 * i,
			400,
			i === 4 || i === 8 ? 45 : 20,
			2
		]);
		const doubts = (change?: RowChange) => {
			const { rows: read } = check(uses, rows, { changes: change ? { 6: change } : {} });
			return Object.fromEntries(
				read.flatMap((row) => (row.doubts.length > 0 ? [[row.row, codes(row)]] : []))
			);
		};
		expect(doubts()).toEqual({
			5: ['warning:consumption'],
			6: ['odometer_order:odometer']
		});
		expect(doubts({ values: { odometer: '7000' } })).toEqual({
			5: ['warning:consumption'],
			9: ['warning:consumption']
		});
		// Left out, its 400 km are missing on the next row.
		expect(doubts({ skip: true })).toEqual({
			5: ['warning:consumption'],
			7: ['trip:trip_a'],
			9: ['warning:consumption']
		});
	});

	it('checks the order of the readings like the server, also against stored stops', () => {
		const readings = [5000, 5200, 5100, 5300, 5300, 9000, 5400, null, 5350, 5600];
		const rows = readings.map((km, i): Value[] => [`2026-01-${10 + i}`, km, 10, 2, 20]);
		const between = existing({
			id: '0193e7a0-0000-7000-8000-0000000000aa',
			occurred_at: '2026-01-14T18:00:00+01:00',
			local_date: '2026-01-14',
			odometer_km: '5320',
			volume_l: '9'
		});
		const { rows: read } = check(USUAL, rows, { target: { stops: [between] } });
		const list = [...read.map(({ shown }) => shown!), between].map((stop) => ({
			id: stop.id,
			occurredAt: stop.occurred_at,
			odometerKm: stop.odometer_km ? dec(stop.odometer_km) : null
		}));
		const expected = list.slice(0, -1).map((stop) => checkOdometerOrder(list, stop) !== null);
		expect(read.map((row) => codes(row).includes('odometer_order:odometer'))).toEqual(expected);
		expect(expected).toContain(true);
		expect(read[2].doubts[0].values).toMatchObject({
			previous: '5200',
			previous_row: '2',
			next: '5300'
		});
	});

	it('leaves out what the vehicle has already, unless told otherwise', () => {
		const twin = existing({
			occurred_at: '2026-02-10T07:10:00+01:00',
			local_date: '2026-02-10',
			odometer_km: '5250'
		});
		const target = { stops: [twin] };
		const once = check(USUAL, usual(), { target });
		expect(once.rows[1]).toMatchObject({ skipped: 'duplicate', duplicateOf: twin.id });
		expect(stopsToImport(once.rows)).toHaveLength(7);
		const again = check(USUAL, usual(), { target, changes: { 2: { skip: false } } });
		expect(stopsToImport(again.rows)).toHaveLength(8);
		// The server refuses a stop that is there already unless it is told.
		expect(stopsToImport(again.rows).filter((row) => row.allow_duplicate)).toEqual([
			expect.objectContaining({ row: 2 })
		]);
		// Another reading and another amount: another stop.
		const other = { stops: [{ ...twin, odometer_km: '5240', paid_total: '19.00' }] };
		expect(check(USUAL, usual(), { target: other }).rows[1].skipped).toBeNull();
	});

	it('asks whether a price of 0 was free, and takes it as free then', () => {
		const rows: Value[][] = [['2026-03-01', 1000, 40, 0, 0, '']];
		expect(all(check(USUAL, rows))).toEqual([['free:paid']]);
		const kept = check(USUAL, rows, { changes: { 1: { accepted: ['free:paid'] } } });
		expect(kept.rows[0].doubts.every(({ settled }) => settled)).toBe(true);
		expect(amounts(kept.rows[0])).toEqual({ price: '0', total: null, coupon: null, paid: null });
	});

	it('asks about two equal rows', () => {
		const rows = [...usual(), ['2026-08-10', 6750, 10, 2, 20]];
		expect(codes(check(USUAL, rows).rows[8])).toContain('duplicate');
	});

	it('names the stored stop that follows the last row', () => {
		const later = existing({
			occurred_at: '2026-09-10T07:10:00+02:00',
			local_date: '2026-09-10',
			odometer_km: '7000'
		});
		expect(check(USUAL, usual(), { target: { stops: [later] } }).next?.id).toBe(later.id);
		const marked = { ...later, missed_previous: true };
		expect(check(USUAL, usual(), { target: { stops: [marked] } }).next).toBeNull();
		expect(check(USUAL, usual()).next).toBeNull();
	});

	it('is quick enough for the largest import', () => {
		const rows = Array.from({ length: 5000 }, (_, i): Value[] => [
			new Date(Date.UTC(2010, 0, 1 + i)).toISOString().slice(0, 10),
			1000 + 250 * i,
			10 + (i % 3),
			2,
			null
		]);
		const start = performance.now();
		expect(check(USUAL, rows).rows).toHaveLength(5000);
		// Far above what it takes; with every stop compared with all others it would be minutes.
		expect(performance.now() - start).toBeLessThan(30_000);
	}, 60_000);
});

describe("Gefuel's own export", () => {
	const HEADER =
		'stop_id,occurred_at,odometer_km,volume_l,full_tank,missed_previous_stop,currency,pump_total,pump_price_per_l,coupon_per_l,paid_total,price_entry,paid_entry,fx_rate_to_vehicle_currency,fx_source,fx_rate_date,vehicle_currency,paid_total_in_vehicle_currency,fuel_type,fuel_type_name,station_name,station_lat,station_lon,tags,note,trip_a_km,trip_b_km';
	const own = (lines: string[], options: Options = {}) => {
		const rows = [HEADER, ...lines].map((line) => line.split(','));
		const sheet = openSheet(table(rows));
		// Every cell of a CSV file is a text.
		sheet.rows = rows.map((row) => row.map((text) => (text ? { kind: 'text', text } : null)));
		return { sheet, result: checkRows(sheet, matchColumns(sheet), importOptions(options)) };
	};
	const total =
		"0193e7a0-0000-7000-8000-000000000001,2026-01-05T08:15:30+01:00,5000,40.25,false,true,CHF,74.10,1.841,0.0333,72.75,total,typed,1,same,,CHF,72.75,,,Dorf,47.1,8.1,a\\;b;c,'-5 Grad,250.5,";
	const unit =
		"0193e7a0-0000-7000-8000-000000000002,2026-02-05T08:15:00Z,,30,true,false,EUR,52.47,1.749,,52.47,unit,calculated,0.94,ecb,2026-02-05,CHF,49.32,diesel,,'Dorf,,,,,,";

	it('comes back as it was, without a question', () => {
		const { sheet, result } = own([total, unit]);
		expect(sheet.own).toBe(true);
		expect(stopsToImport(result.rows).map(({ stop }) => stop)).toMatchObject([
			{
				occurred_at: '2026-01-05T08:15:30+01:00',
				odometer_km: '5000',
				is_full: false,
				missed_previous: true,
				price_entry: 'total',
				pump_total: '74.1',
				coupon_per_l: '0.0333',
				paid_entry: 'typed',
				paid_total: '72.75',
				station_lat: '47.1',
				tags: ['a;b', 'c'],
				note: '-5 Grad',
				trip_a_km: '250.5'
			},
			{
				occurred_at: '2026-02-05T08:15:00Z',
				odometer_km: null,
				price_entry: 'unit',
				pump_price_per_l: '1.749',
				paid_entry: 'calculated',
				currency: 'EUR',
				fx_rate: '0.94',
				fuel_type: 'diesel',
				// Not the mark of the export: it stands before a letter.
				station_name: "'Dorf"
			}
		]);
		expect(result.rows.some(isOpen)).toBe(false);
	});

	it('drops a rate that leads to another currency than the one of the vehicle', () => {
		const { result } = own([unit], { vehicle: { currency: 'GBP' } });
		expect(result.rows[0].stop).toMatchObject({ currency: 'EUR', fx_rate: null });
	});
});

it('a whole file: from the bytes to the requests', () => {
	const text = (value: string) => `<c t="inlineStr"><is><t>${value}</t></is></c>`;
	const number = (value: number) => `<c><f>A1</f><v>${value}</v></c>`;
	const day = (serial: number) => `<c s="1"><v>${serial}</v></c>`;
	const line = (...cells: string[]) => `<row>${cells.join('')}</row>`;
	const header = [
		'Datum',
		'Kilometerstand',
		'Liter',
		'Preis CHF/L',
		'Rabatt CHF/L',
		'Total',
		'Bezahlt',
		'Verbrauch',
		'Notiz'
	];
	const dash = text('-');
	const litres = [11.37, 10.82, 12.05, 11.64, 10.93, 11.51];
	const stops = litres.map((l, i) => {
		const total = l * (1.859 - 0.05);
		const paid = Math.floor(total * 20) / 20;
		return {
			paid,
			xml: line(
				day(46040 + 14 * i),
				number(5250 + 250 * i),
				number(l),
				number(1.859),
				number(0.05),
				number(total),
				number(paid),
				number(l / 2.5),
				dash
			)
		};
	});
	const file = xlsx({
		formats: ['dddd, d. mmmm yyyy'],
		sheets: {
			Tabelle1:
				line(...header.map(text)) +
				line(day(46026), number(5000), dash, dash, dash, dash, dash, dash, text('Tank voll')) +
				stops.map(({ xml }) => xml).join('') +
				line() +
				line(
					text('Mittel'),
					dash,
					number(11.4),
					number(1.859),
					number(0.05),
					number(20.6),
					number(20.5),
					number(4.5)
				)
		}
	});
	const sheet = openSheet(readTables(file)[0]);
	const match = matchColumns(sheet);
	expect(match.columns.filter(({ certain }) => !certain)).toEqual([]);
	const result = checkRows(sheet, match, importOptions({}));
	expect(result.start).toMatchObject({ date: '2026-01-04', odometer_km: '5000', tankFull: true });
	expect(result.left.map(({ reason }) => reason)).toEqual(['start', 'empty', 'total']);
	expect(all(result).flat()).toEqual([]);
	expect(result.rows.map(({ shown }) => Number(shown?.paid_total))).toEqual(
		stops.map(({ paid }) => paid)
	);
	expect(result.rows.map(({ stop }) => Number(stop?.volume_l))).toEqual(litres);
	expect(result.rows[0].stop).toMatchObject({ pump_price_per_l: '1.859', coupon_per_l: '0.05' });
});
