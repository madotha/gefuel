import {
	catalogues,
	fieldKeys,
	namedUses,
	SURE,
	type EntryKind,
	type FieldKey,
	type Need,
	type Use
} from './fields.ts';
import { dateOrderOf, dateParts, readDate, type DateOrder } from './dates.ts';
import { numberText, separatorOf } from './numbers.ts';
import { rowsBelow, type Sheet } from './structure.ts';
import type { Cell } from './table.ts';

/** `calculated`: Gefuel works it out itself. `note_line`: added to the note as "Header: value". `off`: not taken over. */
export type ColumnUse = Use | 'note_line' | 'off';

export interface ColumnMatch {
	/** The column's index in the rows. */
	index: number;
	use: ColumnUse;
	/** False: to be checked by the person. */
	certain: boolean;
	/** What decided; null: nothing was recognised. */
	by: 'values' | 'name' | null;
}

export interface Match {
	kind: EntryKind;
	columns: ColumnMatch[];
}

/** What only the person can say. */
export type Question = 'day_or_month' | 'full_tank';

export interface Review {
	missing: Need[];
	questions: Question[];
	/** null: has to be asked. */
	dateOrder: DateOrder | null;
}

/** Of the rows of a column so many have to agree with an explanation. */
const MOST = 0.8;
/** So many rows are enough for being sure. */
const SURE_ROWS = 3;
/** The search for litres, price and amount looks at so many rows; what it finds is checked with all. */
const PROBE = 40;

const median = (values: number[]): number =>
	values.length === 0 ? NaN : [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)];

const known = (values: number[]): number[] => values.filter((value) => !Number.isNaN(value));

/** All texts of a column. */
export const textsOf = (sheet: Sheet, index: number): string[] =>
	rowsBelow(sheet).flatMap(({ cells }) => {
		const cell = cells[index];
		return cell?.kind === 'text' ? [cell.text] : [];
	});

/** The separator of the texts in a column, else the one of the sheet. */
export const columnSeparator = (sheet: Sheet, index: number) =>
	separatorOf(textsOf(sheet, index).filter((text) => dateParts(text) === null)) ?? sheet.separator;

/** Floating point is good enough to recognise a column. What is imported is read again, exactly. */
function numbersOf(cells: readonly (Cell | undefined)[], sheet: Sheet, index: number): number[] {
	const separator = columnSeparator(sheet, index);
	const distance = namedUses(headerOf(sheet, index), 'fuel_stop')[0]?.use === 'odometer';
	return cells.map((cell) => {
		if (cell?.kind === 'number') return Number(cell.value);
		if (cell?.kind !== 'text') return NaN;
		return Number(numberText(cell.text, separator, distance) ?? NaN);
	});
}

const headerOf = (sheet: Sheet, index: number): string =>
	sheet.columns.find((column) => column.index === index)?.header ?? '';

const isDay = (cell: Cell | undefined): boolean =>
	cell?.kind === 'date'
		? cell.date !== null
		: cell?.kind === 'text' &&
			(readDate(cell.text, 'dmy') !== null || readDate(cell.text, 'mdy') !== null);

const isTime = (cell: Cell | undefined): boolean =>
	(cell?.kind === 'date' && cell.date === null) ||
	(cell?.kind === 'text' && /^\d{1,2}:\d{2}(?::\d{2})?(?:\s*uhr)?$/i.test(cell.text));

/** Of the rows where both have a value and it says something: how many agree, and how many there are. */
function agreement(
	column: number[],
	expected: number[],
	tolerance: number
): { share: number; rows: number } {
	let [rows, equal] = [0, 0];
	column.forEach((value, i) => {
		const wanted = expected[i];
		if (Number.isNaN(value) || Number.isNaN(wanted)) return;
		if (Math.abs(value) <= tolerance && Math.abs(wanted) <= tolerance) return;
		rows += 1;
		if (Math.abs(value - wanted) <= tolerance + Math.abs(wanted) * 1e-9) equal += 1;
	});
	return { share: rows === 0 ? 0 : equal / rows, rows };
}

/** A till rounds to 5 cents, and the calculation itself to one. */
const AMOUNT = 0.0601;
/** Amounts without decimals (yen, or somebody who rounds them) are up to one half off. */
const toleranceOf = (amounts: number[]): number =>
	known(amounts).every(Number.isInteger) ? 0.6 : AMOUNT;

interface Numeric {
	index: number;
	values: number[];
	named: { use: Use; score: number }[];
}

const nameScore = (column: Numeric | undefined, ...uses: Use[]): number =>
	Math.max(0, ...(column?.named.filter(({ use }) => uses.includes(use)) ?? []).map((n) => n.score));

/** How much a series varies for its size: litres do, prices hardly. */
function spread(values: number[]): number {
	const all = known(values);
	const mean = all.reduce((sum, value) => sum + value, 0) / all.length;
	return Math.sqrt(all.reduce((sum, value) => sum + (value - mean) ** 2, 0) / all.length) / mean;
}

interface Amounts {
	volume: Numeric;
	price: Numeric;
	coupon: Numeric | null;
}

/**
 * Litres, price and discount per litre: the columns whose product is another column. A discount counts only when it
 * explains an amount that litres x price does not.
 */
function findAmounts(columns: Numeric[]): Amounts | null {
	const step = Math.max(1, Math.floor((columns[0]?.values.length ?? 0) / PROBE));
	const probe = columns
		.map((column) => {
			const values = column.values.filter((_, i) => i % step === 0);
			return { column, values, middle: median(known(values)), tolerance: toleranceOf(values) };
		})
		.filter(({ middle }) => !Number.isNaN(middle));
	let best: { score: number; found: Amounts } | null = null;
	for (const [i, a] of probe.entries()) {
		for (const b of probe.slice(i + 1)) {
			const product = a.middle * b.middle;
			const amounts = probe.filter(
				(c) => c !== a && c !== b && c.middle > product * 0.4 && c.middle < product * 1.3
			);
			if (amounts.length === 0) continue;
			const isVolume = (x: Numeric, y: Numeric) =>
				nameScore(x, 'volume') + nameScore(y, 'price_per_l');
			const names = isVolume(a.column, b.column) - isVolume(b.column, a.column);
			const first = names === 0 ? spread(a.values) >= spread(b.values) : names > 0;
			const [volume, price] = first ? [a, b] : [b, a];
			const plain = volume.values.map((litres, row) => litres * price.values[row]);
			const fits = (expected: number[]) =>
				amounts.filter(({ values, tolerance }) => {
					const { share, rows } = agreement(values, expected, tolerance);
					return share >= MOST && rows >= 2;
				}).length;
			const bonus = 0.3 * Math.max(0, isVolume(volume.column, price.column));
			const without = fits(plain);
			const consider = (score: number, coupon: Numeric | null) => {
				if (best && best.score >= score) return;
				best = { score, found: { volume: volume.column, price: price.column, coupon } };
			};
			if (without > 0) consider(without + bonus, null);
			for (const c of probe) {
				if (c === a || c === b || !known(c.values).every((v) => v >= 0)) continue;
				const given = c.values.filter((v) => v > 0);
				if (given.length === 0 || median(given) > price.middle / 2) continue;
				const off = c.values.map((v) => (Number.isNaN(v) ? 0 : v));
				const after = plain.map((amount, row) => amount - volume.values[row] * off[row]);
				// Only where there is a discount the two can be told apart.
				const matters = amounts.filter(({ values, tolerance }) => {
					const some = values.map((v, row) => (off[row] > 0 ? v : NaN));
					const told = agreement(some, after, tolerance);
					return (
						told.rows > 0 &&
						told.share >= MOST &&
						agreement(some, plain, tolerance).share < MOST &&
						agreement(values, after, tolerance).share >= MOST
					);
				}).length;
				if (matters > 0) {
					const named = 0.3 * nameScore(c.column, 'coupon_per_l');
					consider(matters + without + 0.5 + bonus + named, c.column);
				}
			}
		}
	}
	return (best as { found: Amounts } | null)?.found ?? null;
}

/** Which field each column is, from its values first and its name second. */
export function matchColumns(sheet: Sheet, kind: EntryKind = 'fuel_stop'): Match {
	const found = new Map<number, ColumnMatch>();
	const result = (): Match => ({
		kind,
		columns: sheet.columns.map(
			({ index }) => found.get(index) ?? { index, use: 'off', certain: true, by: null }
		)
	});
	if (sheet.own || sheet.imperial) return result();
	const free = (use: Use) =>
		use === 'calculated' || ![...found.values()].some((m) => m.use === use);
	const give = (index: number, use: Use, certain: boolean, by: 'values' | 'name') => {
		if (!found.has(index) && free(use)) found.set(index, { index, use, certain, by });
	};

	const below = rowsBelow(sheet);
	const named = new Map(sheet.columns.map(({ index, header }) => [index, namedUses(header, kind)]));
	const nameOf = (index: number, use: Use) =>
		named.get(index)?.find((each) => each.use === use)?.score ?? 0;

	const cellsOf = (index: number) => below.map(({ cells }) => cells[index]);
	const share = (index: number, test: (cell: Cell | undefined) => boolean) => {
		const filled = cellsOf(index).filter(Boolean);
		return filled.length === 0 ? 0 : filled.filter(test).length / filled.length;
	};
	const [day] = sheet.columns
		.map(({ index }) => ({ index, share: share(index, isDay) }))
		.filter((column) => column.share >= 0.5)
		.sort((a, b) => nameOf(b.index, 'date') + b.share - (nameOf(a.index, 'date') + a.share));
	if (day) give(day.index, 'date', true, 'values');
	for (const { index } of sheet.columns) {
		if (share(index, isTime) >= MOST) give(index, 'time', nameOf(index, 'time') >= SURE, 'values');
	}

	// From here on only rows with a day count, oldest first: totals and notes below the table would disturb.
	const order = reviewDates(sheet, day?.index ?? null) ?? 'dmy';
	const dated = below
		.map(({ cells }) => ({ cells, day: day ? dayText(cells[day.index], order) : null }))
		.filter((row) => !day || row.day !== null);
	if (day && isDescending(dated.map((row) => row.day ?? ''))) dated.reverse();
	const numeric: Numeric[] = sheet.columns
		.filter(({ index }) => !found.has(index))
		.map(({ index }) => {
			const cells = dated.map(({ cells }) => cells[index]);
			const values = numbersOf(cells, sheet, index);
			const filled = cells.filter(Boolean).length;
			return {
				index,
				values,
				named: named.get(index) ?? [],
				readable: known(values).length / filled
			};
		})
		.filter(({ readable }) => readable >= 0.6);
	const left = () => numeric.filter(({ index }) => !found.has(index));

	const odometer = findOdometer(numeric);
	if (odometer) give(odometer.column.index, 'odometer', odometer.certain, odometer.by);
	const steps = odometer ? stepsOf(odometer.column.values) : [];
	const trips = left()
		.map((column) => ({ column, ...agreement(column.values, steps, 2) }))
		.filter(({ share, rows }) => share >= MOST && rows >= 2)
		.sort((a, b) => nameScore(b.column, 'trip_a') - nameScore(a.column, 'trip_a'));
	trips.forEach(({ column, rows }, i) =>
		give(column.index, i === 0 ? 'trip_a' : 'calculated', rows >= SURE_ROWS, 'values')
	);

	const candidates = left().filter((column) => nameScore(column, 'trip_b') < SURE);
	const amounts = findAmounts(candidates);
	if (amounts) explainAmounts(amounts, left, steps, give);
	else explainByNames(left(), give);

	// What the values do not explain goes by its name. An amount that the calculation contradicts is not sure.
	const isNumeric = new Set(numeric.map(({ index }) => index));
	const numberTypes = ['distance', 'number'];
	const { fields } = catalogues[kind];
	const rest = sheet.columns
		.filter(({ index }) => !found.has(index))
		.flatMap(({ index }) => (named.get(index) ?? []).map((each) => ({ index, ...each })))
		.sort((a, b) => b.score - a.score);
	const filled = (index: number) => cellsOf(index).some(Boolean);
	// Beside a discount an amount may be the one before it or after it, and nothing has decided that.
	const open = amounts !== null || rest.some(({ use }) => use === 'coupon_per_l');
	const litres = numeric.find(
		({ index }) => found.get(index)?.use === 'volume' || nameOf(index, 'volume') >= SURE
	);
	for (const { index, use: wanted, score } of rest) {
		const middle = median(known(numeric.find((column) => column.index === index)?.values ?? []));
		// "Price" can be the whole amount: nothing but its size says so.
		const whole = wanted === 'price_per_l' && !amounts && litres !== undefined && middle >= 5;
		const use = whole ? 'paid' : wanted;
		if (!filled(index)) continue;
		if (use !== 'calculated') {
			const { type } = fields[use];
			if (type === 'date' || type === 'time') continue;
			if (numberTypes.includes(type) && !isNumeric.has(index)) continue;
			if (use === 'odometer' && odometer) continue;
		}
		const unsure =
			whole ||
			(['pump_total', 'effective', 'paid'].includes(use) && open) ||
			(['price_per_l', 'volume'].includes(use) && amounts !== null);
		const generic = use === 'coupon_per_l' && !amounts?.coupon;
		give(index, use, score >= SURE && !unsure && !generic, 'name');
	}
	guessTexts(sheet, found, give, cellsOf);
	return result();
}

function guessTexts(
	sheet: Sheet,
	found: Map<number, ColumnMatch>,
	give: (index: number, use: Use, certain: boolean, by: 'values' | 'name') => void,
	cellsOf: (index: number) => (Cell | undefined)[]
): void {
	for (const { index } of sheet.columns) {
		if (found.has(index)) continue;
		const texts = cellsOf(index).flatMap((cell) => (cell?.kind === 'text' ? [cell.text] : []));
		if (texts.length < 2 || texts.some((text) => numberText(text, null, false) !== null)) continue;
		if (texts.every((text) => /^[A-Z]{3}$/.test(text))) give(index, 'currency', false, 'values');
		else if (texts.every((text) => yesOrNo(text) !== null)) continue;
		else if (new Set(texts).size <= texts.length * 0.7) give(index, 'station', false, 'values');
		else if (median(texts.map((text) => text.length)) > 15) give(index, 'note', false, 'values');
	}
}

/** Driven since the row before, where both have a reading. */
const stepsOf = (readings: number[]): number[] =>
	readings.map((reading, i) => (i === 0 ? NaN : reading - readings[i - 1]));

function findOdometer(
	columns: Numeric[]
): { column: Numeric; certain: boolean; by: 'values' | 'name' } | null {
	const [best] = columns
		.map((column) => {
			const readings = known(column.values);
			const steps = stepsOf(readings).slice(1);
			const rising = steps.filter((step) => step >= 0).length / (steps.length || 1);
			const mean = (readings.at(-1)! - readings[0]) / (steps.length || 1);
			const name = nameScore(column, 'odometer');
			const other = Math.max(
				0,
				...column.named.filter((n) => n.use !== 'odometer').map((n) => n.score)
			);
			// A running number rises by 1, a running total of litres by a tank.
			const rises = steps.length >= 2 && rising >= 0.9 && mean > 5 && other < SURE;
			return { column, name, rising, mean, rises };
		})
		.filter(({ name, rises }) => rises || name >= 0.6)
		.sort((a, b) => b.name + Number(b.rises) - (a.name + Number(a.rises)) || b.mean - a.mean);
	if (!best) return null;
	const { column, name, rising, rises } = best;
	return {
		column,
		certain: name >= SURE ? rising >= 0.7 : rises && name >= 0.6,
		by: rises ? 'values' : 'name'
	};
}

/** The columns around litres and price: which amount is before the discount, which after, and what is only calculated. */
function explainAmounts(
	{ volume, price, coupon }: Amounts,
	left: () => Numeric[],
	steps: number[],
	give: (index: number, use: Use, certain: boolean, by: 'values' | 'name') => void
): void {
	const litres = volume.values;
	const off = litres.map((_, i) => {
		const value = coupon?.values[i] ?? 0;
		return Number.isNaN(value) ? 0 : value;
	});
	const before = litres.map((l, i) => l * price.values[i]);
	const after = before.map((amount, i) => amount - litres[i] * off[i]);
	const where = (values: number[], test: (i: number) => boolean) =>
		values.map((value, i) => (test(i) ? value : NaN));
	const told = coupon !== null;

	const afters: { column: Numeric; off: number; rows: number }[] = [];
	const befores: Numeric[] = [];
	for (const column of left()) {
		if (column === volume || column === price || column === coupon) continue;
		const tolerance = toleranceOf(column.values);
		const values = where(column.values, (i) => !told || off[i] > 0);
		const isAfter = agreement(values, after, tolerance);
		if (isAfter.share >= MOST && agreement(column.values, after, tolerance).share >= MOST) {
			const apart = known(column.values.map((value, i) => Math.abs(value - after[i])));
			const mean = apart.reduce((sum, value) => sum + value, 0) / apart.length;
			afters.push({ column, off: mean, rows: isAfter.rows });
		} else if (told && agreement(column.values, before, tolerance).share >= MOST) {
			befores.push(column);
		}
	}
	const rows = agreement(litres, litres, 0).rows;
	give(volume.index, 'volume', rows >= SURE_ROWS, 'values');
	give(price.index, 'price_per_l', rows >= SURE_ROWS, 'values');
	if (coupon)
		give(
			coupon.index,
			'coupon_per_l',
			known(coupon.values).some((v) => v > 0),
			'values'
		);

	// Of two amounts after the discount the exact one is the calculated one, and the rounded one was paid.
	const paidName = (column: Numeric) =>
		nameScore(column, 'paid') - nameScore(column, 'effective', 'calculated');
	afters.sort((a, b) =>
		Math.abs(a.off - b.off) > 0.0005 ? b.off - a.off : paidName(b.column) - paidName(a.column)
	);
	afters.forEach(({ column, rows }, i) =>
		give(column.index, i === 0 ? 'paid' : 'calculated', rows >= SURE_ROWS, 'values')
	);
	for (const column of befores) give(column.index, 'calculated', true, 'values');

	const paid = afters[0]?.column.values ?? after;
	const each = (of: (i: number) => number) => litres.map((_, i) => of(i));
	const running = (values: number[]) => {
		let sum = 0;
		return values.map((value) => (sum += Number.isNaN(value) ? 0 : value));
	};
	const derived: [number[], number][] = [
		[each((i) => litres[i] * off[i]), 0.011],
		[each((i) => before[i] - paid[i]), 0.011],
		[each((i) => after[i] - paid[i]), 0.0051],
		[each((i) => paid[i] - after[i]), 0.0051],
		[each((i) => (litres[i] / steps[i]) * 100), 0.06],
		[each((i) => steps[i] / litres[i]), 0.06],
		[each((i) => (paid[i] / steps[i]) * 100), 0.06],
		[each((i) => paid[i] / steps[i]), 0.0051],
		[each((i) => price.values[i] - off[i]), 0.0051],
		[each((i) => paid[i] / litres[i]), 0.0051],
		[running(litres), 0.06],
		[running(paid), 0.06]
	];
	for (const column of left()) {
		const explained = derived.some(([values, tolerance]) => {
			const { share, rows } = agreement(column.values, values, tolerance);
			return share >= MOST && rows >= 2;
		});
		if (explained) give(column.index, 'calculated', true, 'values');
	}
}

/** Without a price per litre: two amounts that are litres x discount apart are the ones before and after it. */
function explainByNames(
	columns: Numeric[],
	give: (index: number, use: Use, certain: boolean, by: 'values' | 'name') => void
): void {
	const best = (use: Use) =>
		columns
			.filter((column) => nameScore(column, use) >= 0.6)
			.sort((a, b) => nameScore(b, use) - nameScore(a, use))[0];
	const [volume, coupon] = [best('volume'), best('coupon_per_l')];
	if (!volume || !coupon) return;
	const others = columns.filter((column) => column !== volume && column !== coupon);
	const off = volume.values.map((l, i) => l * coupon.values[i]);
	for (const high of others) {
		for (const low of others) {
			if (high === low) continue;
			const apart = high.values.map((value, i) => value - low.values[i]);
			const { share, rows } = agreement(apart, off, AMOUNT);
			if (share < MOST || rows < 2) continue;
			give(volume.index, 'volume', true, 'values');
			give(coupon.index, 'coupon_per_l', true, 'values');
			give(high.index, 'pump_total', rows >= SURE_ROWS, 'values');
			give(low.index, 'paid', rows >= SURE_ROWS, 'values');
			return;
		}
	}
}

/** The day of a cell as `YYYY-MM-DD`; null when it holds none. */
const dayText = (cell: Cell | undefined, order: DateOrder): string | null => {
	if (cell?.kind === 'date') return cell.date;
	return cell?.kind === 'text' ? (readDate(cell.text, order)?.date ?? null) : null;
};

/** Newest first: more steps go back than forward. */
export function isDescending(days: readonly string[]): boolean {
	let steps = 0;
	days.forEach((each, i) => {
		if (i > 0 && each !== days[i - 1]) steps += each > days[i - 1] ? 1 : -1;
	});
	return steps < 0;
}

function reviewDates(sheet: Sheet, index: number | null): DateOrder | null {
	const order = index === null ? 'dmy' : dateOrderOf(textsOf(sheet, index));
	// Both orders in one column: what does not fit the first cannot be read, and is asked about row by row.
	return order === 'ask' ? null : order === 'mixed' ? 'dmy' : order;
}

/** What is still missing or has to be asked with these columns; to be called again after each change of them. */
export function reviewColumns(sheet: Sheet, match: Match): Review {
	if (sheet.own) return { missing: [], questions: [], dateOrder: 'dmy' };
	const used = new Set(match.columns.map(({ use }) => use));
	const { needs } = catalogues[match.kind];
	const dateOrder = reviewDates(
		sheet,
		match.columns.find(({ use }) => use === 'date')?.index ?? null
	);
	const questions: Question[] = [];
	if (dateOrder === null) questions.push('day_or_month');
	if (!used.has('full_tank') && !used.has('partial_fill')) questions.push('full_tank');
	return {
		missing: (Object.keys(needs) as Need[]).filter(
			(need) => !needs[need].some((key) => used.has(key))
		),
		questions,
		dateOrder
	};
}

/** The match with another use for one column. A field has one column: the one that had it before is free again. */
export function setUse(match: Match, index: number, use: ColumnUse): Match {
	const single = (fieldKeys as ColumnUse[]).includes(use);
	return {
		...match,
		columns: match.columns.map((column) => {
			if (column.index === index) return { index, use, certain: true, by: null };
			return single && column.use === use ? { ...column, use: 'off', certain: false } : column;
		})
	};
}

/** The column of a field; null without one. */
export const columnOf = (match: Match, use: FieldKey): number | null =>
	match.columns.find((column) => column.use === use)?.index ?? null;

/** A cell that says yes or no; null when it says something else. */
export function yesOrNo(text: string): boolean | null {
	const word = text.trim().toLowerCase();
	if (/^(?:x|✓|✔|1|ja|j|yes|y|true|wahr|voll|full)$/.test(word)) return true;
	return /^(?:0|nein|n|no|false|falsch|teil|teilweise|partial)$/.test(word) ? false : null;
}
