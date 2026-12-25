import { describe, expect, it } from 'vitest';
import type { FuelStop, ImportFindings, Vehicle } from '#lib/api/client.ts';
import { standardPlaces } from '#lib/stops/fields.ts';
import { stop as stored } from '#lib/stops/samples.ts';
import {
	answerItems,
	applyFindings,
	changeRows,
	columnGroups,
	doubtGroups,
	duplicates,
	fileProblem,
	hiddenFields,
	needsLook,
	openFlow,
	openQuestions,
	openRows,
	requestOf,
	resetRow,
	rowsOf,
	setColumn,
	setFullTank,
	setGoal,
	setHeaderRow,
	setKnown,
	setMissingAfter,
	setTankFull,
	setVehicle,
	stopsToMark,
	summaries,
	usedSheets,
	vehicleErrors,
	type Flow
} from './flow.ts';
import { table, type Value } from './samples.ts';

const HEAD = ['Datum', 'km-Stand', 'Tageskm', 'Liter', 'CHF/L', 'Bezahlt', 'Notiz'];
const START: Value[] = ['2024-12-20', 10000, null, null, null, null, 'Tank war voll'];
const ROWS: Value[][] = [
	['2025-01-10', 10500, 500, 30, 1.8, 54, null],
	['2025-02-10', 11000, 500, 31, 1.8, 55.8, null],
	['2025-12-28', 11500, 500, 32, 1.8, 57.6, null],
	['2026-01-15', 12000, 500, 33, 1.8, 59.4, null]
];
const now = new Date(2026, 5, 1);

const vehicle = (id: string, more: Partial<Vehicle> = {}) =>
	({
		id,
		name: id,
		role: 'owner',
		currency: 'CHF',
		fuel_type: 'petrol',
		vehicle_kind: 'car',
		tank_capacity_l: null,
		...more
	}) as Vehicle;

/** One sheet or several, read, with the questions answered. */
function opened(sheets: Record<string, Value[][]>, vehicles: Vehicle[] = []): Flow {
	let flow = openFlow(
		'tankbuch.xlsx',
		Object.entries(sheets).map(([name, rows]) => table([HEAD, ...rows], name)),
		{ currency: 'CHF', vehicles, now }
	);
	for (const { key, vehicle: typed } of flow.sheets) {
		flow = setVehicle(flow, key, { ...typed, fuel_type: 'petrol' });
		flow = setFullTank(flow, key, 'always');
	}
	return flow;
}

const findings = (flow: Flow, rows: ImportFindings['rows']): ImportFindings[] => {
	const [{ goal, newId }] = usedSheets(flow);
	return [{ vehicle_id: goal === 'new' ? newId : goal!, errors: [], rows }];
};
const finding = (
	row: number,
	field: string,
	code: string,
	more: Partial<ImportFindings['rows'][number]> = {}
) => ({ row, errors: [{ field, code }], duplicate_of: null, neighbours: null, ...more });
const titles = (flow: Flow) => doubtGroups(flow).map(({ key }) => key);

describe('where the sheets go', () => {
	it('makes a new vehicle of each sheet with stops, and leaves the others out', () => {
		const flow = openFlow(
			'a.ods',
			[table([HEAD, ...ROWS], 'Kombi'), table([['Ideen'], ['Dachbox']], 'Notizen')],
			{ currency: 'EUR', vehicles: [], now }
		);
		expect(flow.file.kind).toBe('ods');
		expect(flow.sheets.map(({ goal }) => goal)).toEqual(['new', 'none']);
		expect(flow.sheets[0]).toMatchObject({
			found: { stops: 4, from: '2025', to: '2026' },
			vehicle: { name: 'Kombi', currency: 'EUR', fuel_type: '' }
		});
	});

	it('takes the vehicle of the same name, and asks when the file has no name', () => {
		const vehicles = [vehicle('Kombi'), vehicle('Bus', { role: 'read_only' })];
		const goal = (name: string) =>
			openFlow('a.csv', [table([HEAD, ...ROWS], name)], { currency: 'CHF', vehicles, now })
				.sheets[0].goal;
		expect(goal('kombi')).toBe('Kombi');
		expect(goal('')).toBeNull();
		expect(goal('Tabelle1')).toBeNull();
		expect(goal('Bus')).toBe('new');
	});

	it('does not go on with one vehicle twice, or a new one that is not complete', () => {
		const vehicles = [vehicle('Kombi')];
		let flow = opened({ Kombi: ROWS, Roller: ROWS }, vehicles);
		expect(vehicleErrors(flow).size).toBe(0);
		flow = setGoal(flow, 1, 'Kombi', vehicles);
		expect([...vehicleErrors(flow)]).toEqual([[1, { goal: 'twice' }]]);
		flow = setGoal(flow, 1, 'new', vehicles);
		flow = setVehicle(flow, 1, { ...flow.sheets[1].vehicle, name: ' ', currency: 'XX' });
		expect([...vehicleErrors(flow)]).toEqual([
			[1, { name: 'required', currency: 'unknown_currency' }]
		]);
	});

	it('says why nothing of a file can be imported', () => {
		const problem = (rows: Value[][]) =>
			fileProblem(openFlow('a.csv', [table(rows)], { currency: 'CHF', vehicles: [], now }));
		expect(problem([])).toBe('nothing');
		expect(
			problem([
				['Date', 'Miles', 'Gallons'],
				['2025-01-10', 100, 5]
			])
		).toBe('imperial');
		// Nothing recognised: the columns can still be chosen by hand.
		expect(
			problem([
				['a', 'b'],
				['x', 'y']
			])
		).toBeNull();
	});
});

describe('columns', () => {
	it('are chosen once for sheets that have the same ones', () => {
		let flow = opened({ Kombi: ROWS, Roller: ROWS.slice(0, 2) });
		expect(columnGroups(flow).map((group) => group.length)).toEqual([2]);
		flow = setColumn(flow, 1, 6, 'off');
		for (const { match } of flow.sheets) {
			expect(match.columns.find(({ index }) => index === 6)?.use).toBe('off');
		}
	});

	it('ask what the file leaves open, until it is answered', () => {
		const flow = openFlow(
			'a.csv',
			[
				table([HEAD, ['03/04/2025', 100, null, 30, 1.8, 54], ['05/06/2025', 600, 500, 30, 1.8, 54]])
			],
			{ currency: 'CHF', vehicles: [], now }
		);
		expect(openQuestions(flow.sheets[0])).toEqual(['day_or_month', 'full_tank']);
		expect(openQuestions(setFullTank(flow, 0, 'mostly').sheets[0])).toEqual(['day_or_month']);
	});

	it('are looked at anew with another header row, and what was said about rows goes', () => {
		let flow = opened({ Kombi: ROWS });
		const { rows } = rowsOf(flow.sheets[0]);
		flow = changeRows(flow, [{ sheet: flow.sheets[0], row: rows[0] }], { skip: true });
		flow = setHeaderRow(flow, 0, 1);
		expect(flow.sheets[0].changes.size).toBe(0);
		expect(flow.sheets[0].sheet.headerRow).toBe(1);
	});
});

describe('rows', () => {
	it('go straight to the summary when nothing is open', () => {
		const flow = opened({ Kombi: [START, ...ROWS] });
		expect(titles(flow)).toEqual([]);
		expect(needsLook(flow)).toBe(false);
	});

	it('stand together by their reason, what must be settled first, and take one answer', () => {
		const rows = ROWS.map((row, i) => (i === 1 || i === 2 ? [...row.slice(0, 5), 40, null] : row));
		rows[3] = [...rows[3].slice(0, 1), 9000, ...rows[3].slice(2)];
		let flow = opened({ Kombi: rows });
		expect(titles(flow)[0]).toMatch(/^must:odometer_order/);
		expect(openRows(flow)).toBe(1);
		const paid = doubtGroups(flow).find(({ key }) => key.includes('paid_below'))!;
		expect(paid.items).toHaveLength(2);
		flow = answerItems(flow, paid.items, 'accept');
		flow = answerItems(flow, doubtGroups(flow)[0].items, 'skip');
		expect(openRows(flow)).toBe(0);
		expect(doubtGroups(flow)).toEqual([]);
		expect(requestOf(flow, 'store')?.vehicles[0].fuel_stops.map(({ row }) => row)).toEqual([
			1, 2, 3
		]);
		// Taken back, it is asked again.
		const [{ row }] = [rowsOf(flow.sheets[0]).rows[3]].map((each) => ({ row: each }));
		flow = resetRow(flow, { sheet: flow.sheets[0], row });
		expect(openRows(flow)).toBe(1);
	});

	it('have no answer for several readings at once: one of them may be right', () => {
		const rows = ROWS.map((row, i) => [row[0], [10500, 11500, 11000, 12000][i], ...row.slice(2)]);
		const [{ items, actions }] = doubtGroups(opened({ Kombi: rows }));
		expect(items).toHaveLength(2);
		expect(actions).toEqual([]);
		expect(items[0].doubt.actions).toContain('skip');
	});

	it('that are on the vehicle already stay out unless the person wants them', () => {
		const there = vehicle('Kombi');
		const same = stored({
			id: 's1',
			occurred_at: '2025-01-10T08:00:00+01:00',
			local_date: '2025-01-10',
			odometer_km: '10500',
			volume_l: '30'
		});
		const later: FuelStop = { ...same, id: 's2', local_date: '2026-03-01', odometer_km: '12400' };
		later.occurred_at = '2026-03-01T08:00:00+01:00';
		let flow = setKnown(opened({ Kombi: ROWS }, [there]), 0, {
			stops: [same, later],
			stations: []
		});
		expect(requestOf(flow, 'check')).toMatchObject({ vehicles: [{ vehicle_id: 'Kombi' }] });
		expect(requestOf(flow, 'check')?.vehicles[0].fuel_stops).toHaveLength(3);
		const [{ sheet, rows }] = duplicates(flow);
		flow = changeRows(flow, [{ sheet, row: rows[0] }], { skip: false });
		expect(requestOf(flow, 'check')?.vehicles[0].fuel_stops[0].allow_duplicate).toBe(true);
		// The vehicle goes on after the last row.
		expect(stopsToMark(flow)).toEqual([]);
		flow = setMissingAfter(flow, 0, true);
		expect(stopsToMark(flow).map(({ stop }) => stop.id)).toEqual(['s2']);
	});
});

describe('what the server says', () => {
	it('stands at its row until that row is another one', () => {
		let flow = opened({ Kombi: ROWS });
		({ flow } = applyFindings(
			flow,
			findings(flow, [finding(2, 'note', 'invalid'), finding(3, 'fx_rate', 'fx_rate_required')])
		));
		expect(titles(flow)).toEqual(['must:refused:note:invalid', 'must:rate_missing:fx_rate:CHF']);
		expect(openRows(flow)).toBe(2);
		const [{ items }] = doubtGroups(flow);
		flow = changeRows(flow, items, { values: { note: 'Neu' } });
		expect(titles(flow)).toEqual(['must:rate_missing:fx_rate:CHF']);
	});

	it('about a reading counts until something in the sheet is changed', () => {
		let flow = opened({ Kombi: ROWS });
		const previous = {
			row: null,
			stop_id: 's9',
			occurred_at: '2025-02-01T10:00:00Z',
			odometer_km: '11200'
		};
		({ flow } = applyFindings(
			flow,
			findings(flow, [
				finding(2, 'odometer_km', 'odometer_out_of_order', { neighbours: { previous, next: null } })
			])
		));
		expect(doubtGroups(flow)[0].items[0].doubt).toMatchObject({
			code: 'odometer_order',
			values: { previous: '11200' }
		});
		const { rows } = rowsOf(flow.sheets[0]);
		flow = changeRows(flow, [{ sheet: flow.sheets[0], row: rows[0] }], { skip: true });
		expect(openRows(flow)).toBe(0);
	});

	it('about a reading beside the wrong one does not make that one wrong, too', () => {
		const rows = ROWS.map((row, i) => (i === 2 ? [row[0], 1150, ...row.slice(2)] : row));
		let flow = opened({ Kombi: rows });
		const order = (row: number) => finding(row, 'odometer_km', 'odometer_out_of_order');
		({ flow } = applyFindings(flow, findings(flow, [order(2), order(3)])));
		expect(openRows(flow)).toBe(1);
		expect(doubtGroups(flow)[0].items.map(({ row }) => row.row)).toEqual([3]);
	});

	it('about a stop that is there leaves the row out, and about the vehicle goes to its fields', () => {
		let flow = opened({ Kombi: ROWS });
		({ flow } = applyFindings(
			flow,
			findings(flow, [{ row: 1, errors: [], duplicate_of: 's1', neighbours: null }])
		));
		expect(duplicates(flow)[0].rows.map(({ row }) => row)).toEqual([1]);
		const wrong = applyFindings(flow, [
			{ ...findings(flow, [])[0], errors: [{ field: 'name', code: 'invalid' }] }
		]);
		expect([...wrong.vehicles]).toEqual([[0, { name: 'invalid' }]]);
	});

	it('about an ID that is taken gives new ones', () => {
		const flow = opened({ Kombi: ROWS });
		const next = applyFindings(flow, findings(flow, [finding(1, 'id', 'id_taken')])).flow;
		expect(next.importId).not.toBe(flow.importId);
		const ids = (each: Flow) =>
			requestOf(each, 'store')!.vehicles[0].fuel_stops.map(({ stop }) => stop.id);
		expect(ids(next)).not.toEqual(ids(flow));
		// The same rows keep theirs: a repeated request is the same one.
		expect(requestOf(next, 'store')).toEqual(requestOf(next, 'store'));
	});
});

describe('the summary', () => {
	it('counts per year, from the purchase on when the tank was full', () => {
		let flow = opened({ Kombi: [START, ...ROWS] });
		const [{ all, years }] = summaries(flow);
		expect(all).toMatchObject({ stops: 4, km: '2000', litres: '126', per100: '6.30' });
		expect(Number(all.paid)).toBe(226.8);
		expect(years.map(({ year, stops, km }) => [year, stops, km])).toEqual([
			['2026', 1, '500'],
			['2025', 3, '1500']
		]);
		expect(requestOf(flow, 'store')?.vehicles[0].new).toMatchObject({
			purchase_date: '2024-12-20',
			purchase_odometer_km: '10000',
			purchase_full_tank: true
		});
		flow = setTankFull(flow, 0, false);
		expect(summaries(flow)[0].all).toMatchObject({ km: '1500', per100: '6.40' });
		expect(requestOf(flow, 'store')?.vehicles[0].new?.purchase_full_tank).toBe(false);
	});

	it('names the fields it fills that the form hides', () => {
		const flow = opened({ Kombi: ROWS });
		expect(hiddenFields(flow, standardPlaces())).toEqual(['trip_a']);
		expect(hiddenFields(flow, { ...standardPlaces(), trip_a: 'more' })).toEqual([]);
	});
});
