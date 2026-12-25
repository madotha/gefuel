/**
 * The import as the pages go through it: one value that every answer replaces by a new one, and what follows from it. Nothing here
 * knows a page or the network; `ImportPage` (routes/settings/import) sends and shows.
 *
 * A sheet that did not change stays the same object, so its rows are calculated once (`rowsOf`).
 */
import type {
	FieldError,
	FileKind,
	FuelStop,
	ImportFindings,
	ImportRequest,
	Station,
	Vehicle
} from '#lib/api/client.ts';
import {
	add,
	compare,
	dec,
	formatDecimal,
	per100Km,
	segments,
	sortStops,
	sub,
	type ConsumptionStop,
	type Decimal,
	type FullAtPurchase
} from '#lib/calc/index.ts';
import { purchaseOf, timelineOf } from '#lib/offline/provisional.ts';
import { filledFields, type FieldKey as FormField, type Places } from '#lib/stops/fields.ts';
import { uuidv7 } from '#lib/uuid.ts';
import { checkVehicle, emptyVehicle, type VehicleValues } from '#lib/vehicles/form.ts';
import { canLog, fuelTypes } from '#lib/vehicles/vehicles.ts';
import { classify, type Classified } from './classify.ts';
import { currencyCode } from './currencies.ts';
import { readDate, type DateOrder } from './dates.ts';
import { doubtKey, must, type Doubt, type DoubtAction } from './doubt.ts';
import { isOpen, stopsToImport, type CheckedRows } from './doubts.ts';
import type { FieldKey, Need } from './fields.ts';
import { checkRows } from './index.ts';
import { columnOf, matchColumns, reviewColumns, setUse, textsOf } from './match.ts';
import type { ColumnUse, Match, Question } from './match.ts';
import {
	FIELDS,
	rowIds,
	type Answers,
	type Changes,
	type ImportRow,
	type RowChange
} from './rows.ts';
import { openSheet, rowsBelow, sameColumns, vehicleName, type Sheet } from './structure.ts';
import type { Table } from './table.ts';

/** The most stops one import takes; the server refuses more. */
export const STOPS_MAX = 5000;
/** The most vehicles. */
const VEHICLES_MAX = 20;

/** Where a sheet goes: a new vehicle, one that is there (its ID), nowhere. null: not said yet. */
export type Goal = 'new' | 'none' | (string & {}) | null;

/** What the server said about a row, for as long as the row is the one it was asked about. */
interface Finding {
	/** The request of the row. */
	stop: string;
	/** What was said about the sheet then: a reading fits or not beside the other rows. */
	changes: Changes;
	errors: FieldError[];
	duplicateOf: string | null;
	/** For the text of a reading that does not fit. */
	around: Record<string, string>;
}

export interface SheetFlow {
	/** Its place in the file. */
	key: number;
	table: Table;
	sheet: Sheet;
	match: Match;
	/** How many rows look like stops, and the first and last year of them. */
	found: { stops: number; from: string | null; to: string | null };
	goal: Goal;
	/** The existing vehicle it goes to. */
	target: Vehicle | null;
	/** What is typed for a new one. */
	vehicle: VehicleValues;
	/** The ID a new one gets. */
	newId: string;
	idOf: (row: number) => string;
	answers: Answers;
	/** Without a column for it. `mostly`: the exceptions are marked row by row. null: not said yet. */
	fullTank: 'always' | 'mostly' | null;
	/** The switch "the tank was full when bought"; null: as the start row suggests. */
	tankFull: boolean | null;
	/** Between the last row and the next stop in Gefuel one is missing. */
	missingAfter: boolean;
	changes: Changes;
	/** What is on the existing vehicle already. */
	known: { stops: readonly FuelStop[]; stations: readonly Station[] };
	findings: ReadonlyMap<number, Finding>;
	now: Date;
}

export interface Flow {
	file: { name: string; kind: FileKind };
	/** The same for checking and storing: sent twice, it is stored once. */
	importId: string;
	sheets: readonly SheetFlow[];
}

/** By its name: it is only said to the server for the list of imports. */
export const kindOf = (name: string): FileKind =>
	/\.ods$/i.test(name) ? 'ods' : /\.xls[xm]$/i.test(name) ? 'xlsx' : 'csv';

const NOTHING: SheetFlow['known'] = { stops: [], stations: [] };

// ---- The file ----

export type FileProblem = 'imperial' | 'too_large' | 'nothing';

/** Why nothing of the file can be imported; null: go on. */
export function fileProblem({ sheets }: Flow): FileProblem | null {
	if (sheets.some(usable)) return null;
	if (sheets.some(({ sheet }) => sheet.imperial)) return 'imperial';
	return sheets.some(({ table }) => table.refused) ? 'too_large' : 'nothing';
}

/** Whether a sheet holds something that can be imported at all. */
export const usable = ({ table, sheet }: Pick<SheetFlow, 'table' | 'sheet'>): boolean =>
	table.refused === null &&
	!sheet.imperial &&
	sheet.columns.some(({ samples }) => samples.length > 0);

export function openFlow(
	name: string,
	tables: readonly Table[],
	{ currency, vehicles, now }: { currency: string; vehicles: readonly Vehicle[]; now: Date }
): Flow {
	const own = vehicles.filter(canLog);
	const sheets = tables.map((table, key): SheetFlow => {
		const opened = read(table);
		const title = vehicleName(opened.sheet);
		const same = own.find(
			(vehicle) => title !== '' && vehicle.name.trim().toLowerCase() === title.toLowerCase()
		);
		const first = opened.sheet.own ? opened.sheet.rows[1] : undefined;
		const valueOf = (column: string) => {
			const at = opened.sheet.columns.find(({ header }) => header === column)?.index;
			const cell = at === undefined ? null : (first?.[at] ?? null);
			return cell?.kind === 'text' ? cell.text : '';
		};
		const fuel = valueOf('fuel_type');
		// A file without a name for its table says nothing about where it belongs, if there are vehicles.
		const goal = same ? same.id : title === '' && own.length > 0 ? null : 'new';
		return {
			key,
			table,
			...opened,
			goal: usable({ table, ...opened }) && opened.found.stops > 0 ? goal : 'none',
			target: same ?? null,
			vehicle: {
				...emptyVehicle(currencyCode(valueOf('vehicle_currency')) ?? currency),
				name: title,
				fuel_type: (fuelTypes as string[]).includes(fuel) ? fuel : ''
			},
			newId: uuidv7(),
			idOf: rowIds(),
			answers: {},
			fullTank: null,
			tankFull: null,
			missingAfter: false,
			changes: new Map(),
			known: NOTHING,
			findings: new Map(),
			now
		};
	});
	// Nothing was recognised anywhere: the largest one, whose columns can be chosen by hand.
	if (sheets.every(({ goal }) => goal === 'none')) {
		const [largest] = sheets
			.filter(usable)
			.sort((a, b) => b.table.rows.length - a.table.rows.length);
		if (largest) largest.goal = own.length > 0 ? null : 'new';
	}
	return aligned({ file: { name, kind: kindOf(name) }, importId: uuidv7(), sheets });
}

function read(
	table: Table,
	headerRow?: number | null
): Pick<SheetFlow, 'sheet' | 'match' | 'found'> {
	const sheet = openSheet(table, headerRow);
	const match = matchColumns(sheet);
	return { sheet, match, found: foundIn(sheet, match) };
}

function foundIn(sheet: Sheet, match: Match): SheetFlow['found'] {
	const days = sheet.own
		? rowsBelow(sheet).flatMap(({ cells }) => {
				const cell = cells[1] ?? null;
				return cell?.kind === 'text' ? [cell.text.slice(0, 10)] : [];
			})
		: classified(sheet, match, 'dmy').stops.map(({ date }) => date?.date ?? null);
	const known = days.filter((day) => day !== null).sort();
	return {
		stops: days.length,
		from: known[0]?.slice(0, 4) ?? null,
		to: known.at(-1)?.slice(0, 4) ?? null
	};
}

const classified = (sheet: Sheet, match: Match, order: DateOrder): Classified =>
	classify(sheet, match, reviewColumns(sheet, match).dateOrder ?? order);

/** Sheets with the same columns are read the same way: as the one with the most stops says. */
function aligned(flow: Flow): Flow {
	return {
		...flow,
		sheets: flow.sheets.map((each) => {
			const [leader] = alike(flow, each).sort((a, b) => b.found.stops - a.found.stops);
			if (!leader || leader === each) return each;
			const columns = each.match.columns.map(
				(column) => leader.match.columns.find(({ index }) => index === column.index) ?? column
			);
			return { ...each, match: { ...each.match, columns } };
		})
	};
}

/** The sheets that share their columns with this one, itself among them. */
const alike = ({ sheets }: Flow, one: SheetFlow): SheetFlow[] =>
	sheets.filter((each) => each === one || (usable(each) && sameColumns(each.sheet, one.sheet)));

// ---- Changing it ----

type Patch = Partial<Omit<SheetFlow, 'key' | 'table'>>;

function patched(flow: Flow, keys: readonly number[], patch: (sheet: SheetFlow) => Patch): Flow {
	return {
		...flow,
		sheets: flow.sheets.map((each) =>
			keys.includes(each.key) ? { ...each, ...patch(each) } : each
		)
	};
}

export const sheetOf = (flow: Flow, key: number): SheetFlow | undefined =>
	flow.sheets.find((each) => each.key === key);

/** The keys of the sheets that share their columns with this one. */
function groupKeys(flow: Flow, key: number): number[] {
	const one = sheetOf(flow, key);
	return one ? alike(flow, one).map((each) => each.key) : [];
}

export const setGoal = (flow: Flow, key: number, goal: Goal, vehicles: readonly Vehicle[]): Flow =>
	patched(flow, [key], () => ({
		goal,
		target: vehicles.find(({ id }) => id === goal) ?? null,
		// They belong to the vehicle chosen before.
		known: NOTHING,
		findings: new Map()
	}));

export const setVehicle = (flow: Flow, key: number, vehicle: VehicleValues): Flow =>
	patched(flow, [key], () => ({ vehicle }));

export const setColumn = (flow: Flow, key: number, index: number, use: ColumnUse): Flow =>
	patched(flow, groupKeys(flow, key), ({ match }) => ({ match: setUse(match, index, use) }));

export const setAnswers = (flow: Flow, key: number, answers: Answers): Flow =>
	patched(flow, groupKeys(flow, key), (each) => ({ answers: { ...each.answers, ...answers } }));

export const setFullTank = (flow: Flow, key: number, fullTank: SheetFlow['fullTank']): Flow =>
	patched(flow, groupKeys(flow, key), () => ({ fullTank }));

/** Another header row: the columns are looked at from the start, and what was said about rows goes. */
export const setHeaderRow = (flow: Flow, key: number, row: number | null): Flow =>
	aligned(
		patched(flow, groupKeys(flow, key), ({ table }) => ({
			...read(table, row),
			answers: {},
			fullTank: null,
			changes: new Map(),
			findings: new Map()
		}))
	);

export const setTankFull = (flow: Flow, key: number, tankFull: boolean): Flow =>
	patched(flow, [key], () => ({ tankFull }));

export const setMissingAfter = (flow: Flow, key: number, missingAfter: boolean): Flow =>
	patched(flow, [key], () => ({ missingAfter }));

/** What the server has about the existing vehicle now. */
export const setKnown = (flow: Flow, key: number, known: SheetFlow['known']): Flow =>
	patched(flow, [key], () => ({ known }));

/** After "this ID exists already": nothing was stored under them, so new ones are as good. */
export const withNewIds = (flow: Flow): Flow => ({
	...patched(
		flow,
		flow.sheets.map(({ key }) => key),
		() => ({ newId: uuidv7(), idOf: rowIds(), findings: new Map() })
	),
	importId: uuidv7()
});

// ---- Step 2: vehicles ----

/** The sheets that are imported. */
export const usedSheets = ({ sheets }: Flow): SheetFlow[] =>
	sheets.filter(({ goal }) => goal !== 'none');

/** Problems of one sheet by field; `goal`: nothing chosen, or a vehicle that another sheet has already. */
export type VehicleErrors = Record<string, string>;

export function vehicleErrors(flow: Flow): Map<number, VehicleErrors> {
	const errors = new Map<number, VehicleErrors>();
	const taken = new Set<string>();
	for (const { key, goal, vehicle } of usedSheets(flow)) {
		if (goal === null) errors.set(key, { goal: 'required' });
		else if (goal === 'new') {
			const found = { ...checkVehicle(vehicle).errors };
			if (!found.currency && currencyCode(vehicle.currency) === null) {
				found.currency = 'unknown_currency';
			}
			if (Object.keys(found).length > 0) errors.set(key, found);
		} else if (taken.has(goal)) errors.set(key, { goal: 'twice' });
		else taken.add(goal);
	}
	return errors;
}

export const tooManySheets = (flow: Flow): boolean => usedSheets(flow).length > VEHICLES_MAX;

// ---- Step 3: columns ----

/** The used sheets with the same columns, which are looked at once. */
export function columnGroups(flow: Flow): SheetFlow[][] {
	const groups: SheetFlow[][] = [];
	for (const each of usedSheets(flow)) {
		if (each.sheet.own) continue;
		const group = groups.find(([first]) => sameColumns(first.sheet, each.sheet));
		if (group) group.push(each);
		else groups.push([each]);
	}
	return groups;
}

/** What only the person can say, of one sheet of a group. */
export function openQuestions({ sheet, match, answers, fullTank }: SheetFlow): Question[] {
	return reviewColumns(sheet, match).questions.filter((question) =>
		question === 'day_or_month' ? answers.dateOrder === undefined : fullTank === null
	);
}

/** Without these nothing can be imported. A missing odometer only costs the consumption. */
export const missingNeeds = ({ sheet, match }: SheetFlow): Need[] =>
	reviewColumns(sheet, match).missing.filter((need) => need !== 'odometer');

export const hasTime = ({ match }: SheetFlow): boolean => columnOf(match, 'time') !== null;

/** A date of the file that means another day the other way round. */
export function dateExample({ sheet, match }: SheetFlow): string {
	const at = columnOf(match, 'date');
	const texts = at === null ? [] : textsOf(sheet, at);
	return (
		texts.find((text) => readDate(text, 'dmy')?.date !== readDate(text, 'mdy')?.date) ??
		texts[0] ??
		''
	);
}

/** Some rows for the table on the desktop, in the sheet's order: the start, stops, and one of what is left out. */
export function exampleRows({ sheet, match }: SheetFlow): { row: number; left: string | null }[] {
	const { stops, left } = classified(sheet, match, 'dmy');
	const shown = left.filter(({ reason }) => reason !== 'empty');
	return [
		...stops.slice(0, 4).map(({ row }) => ({ row, left: null })),
		...shown.filter(({ reason }) => reason === 'start').map(({ row }) => ({ row, left: 'start' })),
		...shown
			.filter(({ reason }) => reason !== 'start')
			.slice(0, 2)
			.map(({ row, reason }) => ({ row, left: reason }))
	].sort((a, b) => a.row - b.row);
}

// ---- Step 4: rows ----

const calculated = new WeakMap<SheetFlow, CheckedRows>();

export const currencyFor = ({ target, vehicle }: SheetFlow): string =>
	target?.currency ?? currencyCode(vehicle.currency) ?? vehicle.currency;

/** The rows of a sheet with their doubts, those of the server included. */
export function rowsOf(each: SheetFlow): CheckedRows {
	const known = calculated.get(each);
	if (known) return known;
	const { sheet, match, answers, changes, target, vehicle, idOf, now } = each;
	const rows = withFindings(
		each,
		checkRows(sheet, match, {
			answers,
			changes,
			idOf,
			target: {
				...each.known,
				now,
				vehicle: target ?? {
					currency: currencyFor(each),
					fuel_type: vehicle.fuel_type as Vehicle['fuel_type'],
					vehicle_kind: vehicle.vehicle_kind as Vehicle['vehicle_kind']
				}
			}
		})
	);
	calculated.set(each, rows);
	return rows;
}

/** Texts, which the form's check leaves to the server. */
const OTHER_FIELDS: Record<string, FieldKey> = {
	station_name: 'station',
	fuel_type_other: 'fuel',
	tags: 'tags',
	note: 'note'
};

function withFindings({ findings, changes }: SheetFlow, checked: CheckedRows): CheckedRows {
	if (findings.size === 0) return checked;
	const ordered = !checked.rows.some(({ doubts }) =>
		doubts.some((doubt) => doubt.code === 'odometer_order')
	);
	return {
		...checked,
		rows: checked.rows.map((row) => {
			const finding = findings.get(row.row);
			if (!finding || row.skipped !== null || JSON.stringify(row.stop) !== finding.stop) return row;
			const doubts = finding.errors.flatMap(({ field, code }): Doubt[] => {
				if (code === 'odometer_out_of_order') {
					// Found here as well, perhaps at the row beside it, or something was changed since: then it is asked again.
					return !ordered || finding.changes !== changes
						? []
						: [must('odometer_order', 'odometer', finding.around)];
				}
				if (code === 'fx_rate_required') {
					return [must('rate_missing', 'fx_rate', { currency: row.values.currency })];
				}
				return [must('refused', FIELDS[field] ?? OTHER_FIELDS[field] ?? null, { field, code })];
			});
			const again = row.duplicateOf === null ? finding.duplicateOf : null;
			return {
				...row,
				doubts: [...row.doubts, ...doubts],
				duplicateOf: row.duplicateOf ?? again,
				skipped: again !== null && changes.get(row.row)?.skip !== false ? 'duplicate' : row.skipped
			};
		})
	};
}

export interface Item {
	sheet: SheetFlow;
	row: ImportRow;
	doubt: Doubt;
}

/** Rows with the same reason, which can be answered at once. */
export interface DoubtGroup {
	key: string;
	items: Item[];
	/** What fits all of them. */
	actions: DoubtAction[];
}

/** The same row and doubt in the address of what is open. */
export const rowKey = (sheet: SheetFlow, row: ImportRow): string => `${sheet.key}:${row.row}`;

const unsettled = (row: ImportRow): Doubt[] =>
	row.skipped === null ? row.doubts.filter((doubt) => !doubt.settled) : [];

/** What is still to be looked at: what must be settled stands first, else in the order of the file. */
export function doubtGroups(flow: Flow): DoubtGroup[] {
	const groups = new Map<string, Item[]>();
	for (const sheet of usedSheets(flow)) {
		for (const row of rowsOf(sheet).rows) {
			for (const doubt of unsettled(row)) {
				const { severity, values } = doubt;
				const same =
					doubt.code === 'rate_missing'
						? values.currency
						: doubt.code === 'refused'
							? values.code
							: '';
				const key = [severity, doubtKey(doubt), same].join(':');
				groups.set(key, [...(groups.get(key) ?? []), { sheet, row, doubt }]);
			}
		}
	}
	return [...groups]
		.map(([key, items]) => ({
			key,
			items,
			// Of several readings that do not fit some may be right: that is said row by row.
			actions:
				items.length > 1 && items[0].doubt.code === 'odometer_order'
					? []
					: items[0].doubt.actions.filter((action) =>
							items.every(({ doubt }) => doubt.actions.includes(action))
						)
		}))
		.sort((a, b) => Number(b.key.startsWith('must')) - Number(a.key.startsWith('must')));
}

/** Rows that are on the vehicle already and stay out. */
export const duplicates = (flow: Flow): { sheet: SheetFlow; rows: ImportRow[] }[] =>
	usedSheets(flow)
		.map((sheet) => ({
			sheet,
			rows: rowsOf(sheet).rows.filter(({ skipped }) => skipped === 'duplicate')
		}))
		.filter(({ rows }) => rows.length > 0);

/** The rows the person has said something about; a tank that was not full has its own list. */
export const answered = (flow: Flow): { sheet: SheetFlow; row: ImportRow; change: RowChange }[] =>
	usedSheets(flow).flatMap((sheet) =>
		rowsOf(sheet).rows.flatMap((row) => {
			const change = sheet.changes.get(row.row);
			if (!change) return [];
			const { full_tank, ...values } = change.values ?? {};
			const other = { ...change, values };
			const only =
				full_tank !== undefined &&
				Object.values(other).every((value) => value === undefined || isEmpty(value));
			return only ? [] : [{ sheet, row, change }];
		})
	);

const isEmpty = (value: unknown): boolean =>
	typeof value === 'object' && value !== null && Object.keys(value).length === 0;

/** So many rows cannot be imported yet. */
export const openRows = (flow: Flow): number =>
	usedSheets(flow).reduce((sum, sheet) => sum + rowsOf(sheet).rows.filter(isOpen).length, 0);

/** Rows without a reading, of which some have a trip that it could be added up from. */
export const withoutReading = (sheet: SheetFlow): number => {
	const unknown = rowsOf(sheet).rows.filter(({ doubts }) =>
		doubts.some(({ code }) => code === 'odometer_unknown' || code === 'odometer_added_up')
	);
	return unknown.some(({ values }) => values.trip_a_km !== '') ? unknown.length : 0;
};

/** Whether there is anything to look at before the summary. */
export const needsLook = (flow: Flow): boolean =>
	doubtGroups(flow).length > 0 ||
	duplicates(flow).length > 0 ||
	answered(flow).length > 0 ||
	usedSheets(flow).some(
		(sheet) =>
			(sheet.fullTank === 'mostly' && !hasFullTank(sheet)) ||
			rowsOf(sheet).next !== null ||
			withoutReading(sheet) > 0
	);

/** Whether a column says if the tank was full. */
export const hasFullTank = ({ sheet, match }: SheetFlow): boolean =>
	!reviewColumns(sheet, match).questions.includes('full_tank');

/** Adds an answer about rows to what was said before. */
export function changeRows(flow: Flow, items: readonly RowRef[], change: RowChange): Flow {
	return patched(flow, [...new Set(items.map(({ sheet }) => sheet.key))], ({ key, changes }) => {
		const next = new Map(changes);
		for (const { sheet, row } of items) {
			if (sheet.key !== key) continue;
			const before = next.get(row.row) ?? {};
			next.set(row.row, {
				...before,
				...change,
				...(change.values && { values: { ...before.values, ...change.values } }),
				...(change.accepted && {
					accepted: [...new Set([...(before.accepted ?? []), ...change.accepted])]
				})
			});
		}
		return { changes: next };
	});
}
export type RowRef = Pick<Item, 'sheet' | 'row'>;

/** Takes everything back that was said about a row; that its tank was not full stays. */
export function resetRow(flow: Flow, { sheet, row }: RowRef): Flow {
	return patched(flow, [sheet.key], ({ changes }) => {
		const next = new Map(changes);
		const full_tank = next.get(row.row)?.values?.full_tank;
		if (full_tank === undefined) next.delete(row.row);
		else next.set(row.row, { values: { full_tank } });
		return { changes: next };
	});
}

/** The simple answers of a group or a row. */
export function answerItems(
	flow: Flow,
	items: readonly Item[],
	action: 'skip' | 'accept' | 'missed_previous' | 'keep_currency'
): Flow {
	if (action === 'skip') return changeRows(flow, items, { skip: true });
	if (action === 'missed_previous') return changeRows(flow, items, { missedPrevious: true });
	return items.reduce(
		(next, item) => changeRows(next, [item], { accepted: [doubtKey(item.doubt)] }),
		flow
	);
}

/** The fields that can be typed for a row: the one in question first, and those it is compared with. */
export function editableFields({ sheet, match }: SheetFlow, doubts: readonly Doubt[]): FieldKey[] {
	const amounts: FieldKey[] = [
		'volume',
		'price_per_l',
		'coupon_per_l',
		'pump_total',
		'effective',
		'paid'
	];
	const way: FieldKey[] = ['odometer', 'trip_a', 'volume'];
	const wanted = doubts.flatMap(({ code, field, warning }): FieldKey[] => {
		if (code === 'trip' || code === 'gap' || code === 'odometer_order') return ['date', ...way];
		if (code === 'paid_below') return amounts;
		if (code === 'warning') {
			return warning?.kind === 'paid' || warning?.kind === 'price' ? amounts : way;
		}
		return field === null ? [] : [field];
	});
	const asked = doubts.flatMap(({ field }) => (field === null ? [] : [field]));
	const fields = wanted.length > 0 ? wanted : ['date' as const, ...way, ...amounts];
	const has = (key: FieldKey) => sheet.own || columnOf(match, key) !== null || asked.includes(key);
	return [...new Set([...asked, ...fields])].filter(has);
}

// ---- To the server ----

const stopCount = (flow: Flow): number =>
	usedSheets(flow).reduce((sum, sheet) => sum + stopsToImport(rowsOf(sheet).rows).length, 0);

export const tooManyStops = (flow: Flow): boolean => stopCount(flow) > STOPS_MAX;

/** The purchase of a new vehicle as its start row says it. */
export function startOf(sheet: SheetFlow) {
	const { start } = rowsOf(sheet);
	if (sheet.goal !== 'new' || start === null) return null;
	return {
		purchase_date: start.date,
		purchase_odometer_km: start.odometer_km,
		purchase_full_tank: start.odometer_km !== null && (sheet.tankFull ?? start.tankFull)
	};
}

/** null: there is nothing to import. A row that has to be settled first is not in it. */
export function requestOf(flow: Flow, mode: ImportRequest['mode']): ImportRequest | null {
	const vehicles = usedSheets(flow).flatMap((sheet): ImportRequest['vehicles'] => {
		const fuel_stops = stopsToImport(rowsOf(sheet).rows);
		if (fuel_stops.length === 0 || sheet.goal === null) return [];
		if (sheet.goal !== 'new') return [{ vehicle_id: sheet.goal, fuel_stops }];
		const { body } = checkVehicle(sheet.vehicle);
		if (body === null) return [];
		return [{ vehicle_id: sheet.newId, new: { ...body, ...startOf(sheet) }, fuel_stops }];
	});
	if (vehicles.length === 0) return null;
	return { id: flow.importId, mode, file_kind: flow.file.kind, vehicles };
}

export interface Refused {
	flow: Flow;
	/** What is wrong with the new vehicles themselves: that belongs to step 2. */
	vehicles: Map<number, VehicleErrors>;
	/** So many rows are concerned. */
	rows: number;
}

/** Puts what the server found to its rows. `flow` is the one the request was made of. */
export function applyFindings(flow: Flow, findings: readonly ImportFindings[]): Refused {
	const vehicles: Refused['vehicles'] = new Map();
	let count = 0;
	let again = false;
	const next = patched(
		flow,
		usedSheets(flow).map(({ key }) => key),
		(sheet) => {
			const id = sheet.goal === 'new' ? sheet.newId : sheet.goal;
			const found = findings.find(({ vehicle_id }) => vehicle_id === id);
			if (!found) return { findings: new Map() };
			for (const { field, code } of found.errors) {
				if (field === 'vehicle_id') again = true;
				else vehicles.set(sheet.key, { ...vehicles.get(sheet.key), [field]: code });
			}
			const { rows } = rowsOf(sheet);
			const byRow = new Map(rows.map((row) => [row.row, row]));
			const result = new Map<number, Finding>();
			for (const { row, errors, duplicate_of, neighbours } of found.rows) {
				if (errors.some(({ field }) => field === 'id')) again = true;
				count += 1;
				const around: Record<string, string> = {};
				for (const name of ['previous', 'next'] as const) {
					const other = neighbours?.[name];
					if (!other) continue;
					around[name] = other.odometer_km;
					around[`${name}_at`] = other.occurred_at;
					if (other.row != null) around[`${name}_row`] = String(other.row);
				}
				result.set(row, {
					stop: JSON.stringify(byRow.get(row)?.stop ?? null),
					changes: sheet.changes,
					errors: errors.filter(({ field }) => field !== 'id'),
					duplicateOf: duplicate_of ?? null,
					around
				});
			}
			return { findings: result };
		}
	);
	return { flow: again ? withNewIds(next) : next, vehicles, rows: count };
}

/** Stored stops that get the mark "a stop before this one is missing" once the import is stored. */
export const stopsToMark = (flow: Flow): { vehicle: Vehicle; stop: FuelStop }[] =>
	usedSheets(flow).flatMap((sheet) => {
		const { next } = rowsOf(sheet);
		return sheet.missingAfter && sheet.target && next
			? [{ vehicle: sheet.target, stop: next }]
			: [];
	});

/** The fields the import fills although the person has them hidden in the form. */
export function hiddenFields(flow: Flow, places: Places): FormField[] {
	const filled = new Set(
		usedSheets(flow).flatMap((sheet) =>
			rowsOf(sheet).rows.flatMap(({ stop, skipped, values }) =>
				stop && skipped === null ? filledFields(values, currencyFor(sheet)) : []
			)
		)
	);
	return (Object.keys(places) as FormField[]).filter(
		(key) => places[key] === 'hidden' && filled.has(key)
	);
}

// ---- Step 5: summary ----

export interface Line {
	/** null: all of them. */
	year: string | null;
	stops: number;
	/** Between the readings; null: there are no two. */
	km: string | null;
	litres: string;
	paid: string;
	per100: string | null;
}

export interface Summary {
	sheet: SheetFlow;
	currency: string;
	all: Line;
	/** Newest first. */
	years: Line[];
	from: string;
	to: string;
	/** Rows left out by the person. */
	skipped: number[];
	duplicates: number;
	/** Stops in another currency whose rate only the server knows: their amount is not in `paid`. */
	unrated: number;
}

const ZERO = dec('0');
const sum = (values: readonly Decimal[]): Decimal => values.reduce(add, ZERO);

/** Of the stops that are imported, per vehicle. What lies between them and stored stops counts for the later one. */
export function summaries(flow: Flow): Summary[] {
	return usedSheets(flow).flatMap((sheet): Summary[] => {
		const { rows } = rowsOf(sheet);
		const taken = rows.flatMap(({ shown, stop, skipped }) =>
			shown && stop && skipped === null ? [{ shown, stop }] : []
		);
		if (taken.length === 0) return [];
		const currency = currencyFor(sheet);
		const rated = ({ stop }: (typeof taken)[number]) =>
			(stop.currency ?? currency) === currency || stop.fx_rate != null;
		const purchase = purchaseOf(startOf(sheet) ?? sheet.target ?? undefined);
		const timeline = [
			...sheet.known.stops.map(timelineOf),
			...taken.map(({ shown }) => timelineOf(shown))
		];
		const ids = new Set(taken.map(({ shown }) => shown.id));
		const measured = segments(timeline, purchase).filter(
			(segment) => !segment.void && ids.has(segment.endId)
		);
		const ways = waysOf(timeline, purchase).filter(({ id }) => ids.has(id));
		const line = (year: string | null): Line => {
			const inYear = (day: string) => year === null || day.startsWith(year);
			const stops = taken.filter(({ shown }) => inYear(shown.local_date));
			const driven = ways.filter(({ day }) => inYear(day));
			const parts = measured.filter(({ endLocalDate }) => inYear(endLocalDate));
			const per100 = per100Km(
				sum(parts.map(({ volumeL }) => volumeL)),
				sum(parts.map(({ distanceKm }) => distanceKm))
			);
			return {
				year,
				stops: stops.length,
				km: driven.length === 0 ? null : formatDecimal(sum(driven.map(({ km }) => km))),
				litres: formatDecimal(sum(stops.map(({ shown }) => dec(shown.volume_l)))),
				paid: formatDecimal(
					sum(stops.filter(rated).map(({ shown }) => dec(shown.paid_total_vehicle)))
				),
				per100: per100 && formatDecimal(per100)
			};
		};
		const days = taken.map(({ shown }) => shown.local_date).sort();
		const years = [...new Set(days.map((day) => day.slice(0, 4)))].reverse();
		return [
			{
				sheet,
				currency,
				all: line(null),
				years: years.map(line),
				from: days[0],
				to: days.at(-1)!,
				skipped: rows.filter(({ skipped }) => skipped === 'person').map(({ row }) => row),
				duplicates: rows.filter(({ skipped }) => skipped === 'duplicate').length,
				unrated: taken.filter((each) => !rated(each)).length
			}
		];
	});
}

/** From each reading to the next, as the statistics count the kilometres of a year. */
function waysOf(
	timeline: readonly ConsumptionStop[],
	purchase: FullAtPurchase | null
): { id: string; day: string; km: Decimal }[] {
	const ways: { id: string; day: string; km: Decimal }[] = [];
	let last = purchase?.odometerKm ?? null;
	for (const { id, localDate, odometerKm } of sortStops(timeline)) {
		if (odometerKm === null) continue;
		if (last && compare(odometerKm, last) >= 0) {
			ways.push({ id, day: localDate, km: sub(odometerKm, last) });
		}
		last = odometerKm;
	}
	return ways;
}
