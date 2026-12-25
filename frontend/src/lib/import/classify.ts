import { looksLikeDate, readDate, type DateOrder, type ReadDate } from './dates.ts';
import { columnOf, type Match } from './match.ts';
import { rowsBelow, type Sheet } from './structure.ts';
import type { FieldKey } from './fields.ts';
import type { Cell } from './table.ts';

/** Why a row is not a stop: a total or a mean, the reading at the purchase, nothing in it, the header again, only words. */
export type LeftReason = 'total' | 'start' | 'empty' | 'header' | 'text';

export interface StopCells {
	/** From 0, as in the sheet. */
	row: number;
	cells: Cell[];
	/** null: missing or not readable. */
	date: ReadDate | null;
}

export interface Classified {
	stops: StopCells[];
	left: { row: number; reason: LeftReason }[];
	start: StopCells | null;
}

const TOTAL =
	/(?:^|[^\p{L}])(?:summen?|total|totals?|gesamt|insgesamt|mittel|mittelwert|schnitt|durchschnitt|sum|average|avg|mean|ø)(?![\p{L}])/iu;

export function dateOf(cell: Cell | undefined, order: DateOrder): ReadDate | null {
	if (cell?.kind === 'date') {
		return cell.date === null ? null : { date: cell.date, time: cell.time, exact: null };
	}
	return cell?.kind === 'text' ? readDate(cell.text, order) : null;
}

const textOf = (cell: Cell | undefined): string => (cell?.kind === 'text' ? cell.text : '');

/** Which rows are stops. Nothing is dropped without a reason that can be named. */
export function classify(sheet: Sheet, match: Match, order: DateOrder): Classified {
	const at = (key: FieldKey) => columnOf(match, key);
	const [day, reading, litres, trip] = [at('date'), at('odometer'), at('volume'), at('trip_a')];
	const amounts = (['price_per_l', 'pump_total', 'effective', 'paid'] as const).map(at);
	const has = (cells: Cell[], index: number | null) =>
		index !== null && (cells[index] ?? null) !== null;
	const names = sheet.headerRow === null ? [] : sheet.rows[sheet.headerRow];
	const isHeader = (cells: Cell[]) => {
		const texts = cells.map(textOf);
		const same = texts.filter((text, i) => text !== '' && text === textOf(names[i])).length;
		return same >= 2 && same >= texts.filter(Boolean).length / 2;
	};
	const rows = rowsBelow(sheet).map(({ row, cells }) => ({
		row,
		cells,
		date: day === null ? null : dateOf(cells[day], order),
		fuelled: has(cells, litres) || amounts.some((index) => has(cells, index))
	}));
	const sure = rows.filter(({ date, fuelled }) => date && fuelled);
	const [first, last] = [sure.at(0)?.row ?? Infinity, sure.at(-1)?.row ?? -1];
	const oldest = sure.reduce<string | null>(
		(min, { date }) => (min === null || date!.date < min ? date!.date : min),
		null
	);

	const result: Classified = { stops: [], left: [], start: null };
	const starts: StopCells[] = [];
	const number = (cell: Cell | undefined) => (cell?.kind === 'number' ? Number(cell.value) : NaN);
	rows.forEach(({ row, cells, date, fuelled }, i) => {
		const leave = (reason: LeftReason) => result.left.push({ row, reason });
		if (cells.every((cell) => cell === null)) return leave('empty');
		if (isHeader(cells)) return leave('header');
		const stop = { row, cells, date };
		if (date) {
			const beforeAll = oldest === null || date.date <= oldest;
			if (!fuelled && has(cells, reading) && !has(cells, trip) && beforeAll) {
				starts.push(stop);
				return;
			}
			const mapped = match.columns.some(
				({ index, use }) => index !== day && use !== 'calculated' && has(cells, index)
			);
			// A day alone, written ahead for later.
			if (!mapped) return leave('empty');
			result.stops.push(stop);
			return;
		}
		const cell = day === null ? null : (cells[day] ?? null);
		const words = cell ? textOf(cell) : cells.map(textOf).find(Boolean);
		const isTotal = TOTAL.test(words ?? '');
		const between = row > first && row < last && has(cells, reading);
		// The last row, whose day was forgotten: right below a stop, with a reading that goes on.
		const before = rows[i - 1];
		const goesOn =
			cell === null &&
			has(cells, litres) &&
			before?.date &&
			before.fuelled &&
			reading !== null &&
			number(cells[reading]) >= number(before.cells[reading]);
		if (!isTotal && (looksLikeDate(textOf(cell)) || between || goesOn)) {
			result.stops.push(stop);
			return;
		}
		leave(
			cells.some((each) => each && each.kind !== 'text') || isTotal || fuelled ? 'total' : 'text'
		);
	});
	// One row is where it began; a second one like it is a stop without litres, and is asked about.
	starts.sort((a, b) => (a.date!.date < b.date!.date ? -1 : 1));
	result.start = starts[0] ?? null;
	if (result.start) result.left.push({ row: result.start.row, reason: 'start' });
	result.stops.push(...starts.slice(1));
	result.stops.sort((a, b) => a.row - b.row);
	result.left.sort((a, b) => a.row - b.row);
	return result;
}
