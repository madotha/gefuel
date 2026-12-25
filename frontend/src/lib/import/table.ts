/** What the reader makes of a file: plain tables. It knows nothing about fuel, and nothing else leaves the worker. */
export type Cell =
	| null
	| { kind: 'text'; text: string }
	/** A plain decimal string, as the file holds it (with the noise of its floating point, if any). */
	| { kind: 'number'; value: string }
	/** `YYYY-MM-DD` and `HH:mm:ss`. Without a time: a day; without a date: a time of day. */
	| { kind: 'date'; date: string | null; time: string | null }
	/** A formula whose result is not in the file. It is never calculated here. */
	| { kind: 'no_result' };

export interface Table {
	/** The name of the sheet; empty for a CSV file. */
	name: string;
	/** `rows[0]` is row 1 of the sheet. A row ends with its last cell that holds something. */
	rows: Cell[][];
	hidden: boolean;
	/** The sheet is larger than what is read; it has no rows then. */
	refused: 'too_many_rows' | 'too_many_columns' | null;
}

export type ReadErrorCode =
	| 'too_big'
	| 'empty'
	/** Unpacked it is larger than what is read. */
	| 'too_much_content'
	| 'too_many_entries'
	| 'too_many_sheets'
	| 'too_many_rows'
	| 'too_many_columns'
	| 'protected'
	| 'xls'
	| 'numbers'
	| 'unsupported'
	/** A document type or entities: no spreadsheet program writes them. */
	| 'forbidden_xml'
	/** A quoted CSV field does not end, or goes on after its end. */
	| 'csv_quotes'
	| 'damaged'
	| 'too_slow'
	| 'failed';

export class ReadError extends Error {
	constructor(readonly code: ReadErrorCode) {
		super(code);
		this.name = 'ReadError';
	}
}

const MB = 1024 * 1024;

export const limits = {
	fileBytes: 10 * MB,
	/** Unpacked, counted while unpacking: the sizes a file claims are not trusted. */
	entryBytes: 30 * MB,
	allBytes: 50 * MB,
	entries: 200,
	sheets: 20,
	rows: 20_000,
	columns: 60,
	/** Of all sheets together, those that hold something: 5000 stops in 60 columns are 300 000. */
	cells: 500_000,
	/** The same with the empty ones before the last filled one of each row, which are kept, too. */
	places: 1_500_000,
	sheetName: 200,
	/** More is cut off. No field takes as much, so a field with a cut text is always asked about. */
	cellCharacters: 2000
};

export const textCell = (text: string): Cell =>
	text.trim() === '' ? null : { kind: 'text', text: text.slice(0, limits.cellCharacters) };

/**
 * What the sheets of one file may hold together. Each of them can keep to its own limits, and all of them still be too much
 * for the page: a repeated cell costs a file nothing.
 */
export class Budget {
	#cells = 0;
	#places = 0;
	/** `places`: how much longer the row gets. */
	spend(places: number): void {
		this.#cells += 1;
		this.#places += places;
		if (this.#cells > limits.cells || this.#places > limits.places) {
			throw new ReadError('too_much_content');
		}
	}
}

/** Collects the cells of one sheet within the limits. Empty rows and columns count only when something follows. */
export class TableBuilder {
	#rows: Cell[][] = [];
	#refused: Table['refused'] = null;
	readonly #budget: Budget;

	/** The same budget for every sheet of a file. */
	constructor(budget: Budget) {
		this.#budget = budget;
	}

	/** `row` and `column` count from 0. */
	put(row: number, column: number, cell: Cell): void {
		if (cell === null || this.#refused) return;
		if (row >= limits.rows) this.#refused = 'too_many_rows';
		else if (column >= limits.columns) this.#refused = 'too_many_columns';
		else {
			this.#budget.spend(Math.max(0, column + 1 - (this.#rows[row]?.length ?? 0)));
			while (this.#rows.length <= row) this.#rows.push([]);
			const cells = this.#rows[row];
			while (cells.length < column) cells.push(null);
			cells[column] = cell;
		}
	}

	build(name: string, hidden = false): Table {
		return {
			name: name.slice(0, limits.sheetName),
			hidden,
			refused: this.#refused,
			rows: this.#refused ? [] : this.#rows
		};
	}
}

const NUMBER = /^([+-]?)(\d*)(?:\.(\d*))?(?:e([+-]?\d{1,3}))?$/i;

/** A number as files write it ("1.859E-1") as a plain decimal string, or null when it is none that can be meant. */
export function plainNumber(text: string): string | null {
	const match = NUMBER.exec(text.trim());
	if (!match || (match[2] === '' && !match[3])) return null;
	const [, sign, whole, fraction = '', exponent = '0'] = match;
	const shift = Number(exponent);
	if (Math.abs(shift) > 30 || whole.length + fraction.length > 40) return null;
	const digits =
		'0'.repeat(Math.max(0, -shift)) + whole + fraction + '0'.repeat(Math.max(0, shift));
	const point = Math.max(0, -shift) + whole.length + shift;
	const before = digits.slice(0, point).replace(/^0+/, '') || '0';
	const after = digits.slice(point).replace(/0+$/, '');
	const value = after ? `${before}.${after}` : before;
	return sign === '-' && value !== '0' ? `-${value}` : value;
}
