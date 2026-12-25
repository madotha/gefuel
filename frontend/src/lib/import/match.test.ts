import { describe, expect, it } from 'vitest';
import { matchColumns, reviewColumns, setUse } from './match.ts';
import { table, type Value } from './samples.ts';
import { openSheet, sameColumns, vehicleName } from './structure.ts';

/** Day, kilometres since the row before, litres, price, discount per litre. */
const STOPS: [string, number, number, number, number][] = [
	['2026-01-04', 300, 12.41, 1.819, 0],
	['2026-01-17', 262, 11.03, 1.829, 0.05],
	['2026-02-02', 311, 13.27, 1.799, 0.05],
	['2026-02-15', 248, 10.64, 1.849, 0],
	['2026-03-01', 295, 12.18, 1.869, 0.03],
	['2026-03-19', 274, 11.72, 1.859, 0.05],
	['2026-04-06', 322, 13.91, 1.839, 0.05]
];
const till = (amount: number) => Math.round(amount * 20) / 20;

/** The columns a sheet can have, calculated as its formulas would. */
const COLUMNS: Record<string, (i: number) => Value> = {
	day: (i) => STOPS[i][0],
	reading: (i) => STOPS.slice(0, i + 1).reduce((sum, [, km]) => sum + km, 5000),
	km: (i) => STOPS[i][1],
	litres: (i) => STOPS[i][2],
	price: (i) => STOPS[i][3],
	discount: (i) => STOPS[i][4] || '-',
	before: (i) => STOPS[i][2] * STOPS[i][3],
	after: (i) => STOPS[i][2] * (STOPS[i][3] - STOPS[i][4]),
	paid: (i) => till(STOPS[i][2] * (STOPS[i][3] - STOPS[i][4])),
	rounding: (i) => (COLUMNS.after(i) as number) - (COLUMNS.paid(i) as number),
	saved: (i) => STOPS[i][2] * STOPS[i][4],
	consumption: (i) => (STOPS[i][2] / STOPS[i][1]) * 100,
	netPrice: (i) => STOPS[i][3] - STOPS[i][4],
	number: (i) => i + 1,
	place: (i) => ['Dorf', 'Stadt', 'Dorf'][i % 3]
};

/** A sheet with these columns, under these headers. */
const sheetOf = (columns: [string, keyof typeof COLUMNS][]) =>
	openSheet(
		table([
			columns.map(([header]) => header),
			...STOPS.map((_, i) => columns.map(([, name]) => COLUMNS[name](i)))
		])
	);
const uses = (columns: [string, keyof typeof COLUMNS][]) =>
	matchColumns(sheetOf(columns)).columns.map(({ use }) => use);

describe('matchColumns', () => {
	it('decides by the arithmetic that "Total" is the amount after the discount', () => {
		const { columns } = matchColumns(
			sheetOf([
				['Datum', 'day'],
				['Kilometerstand', 'reading'],
				['Strecke', 'km'],
				['Liter', 'litres'],
				['Preis', 'price'],
				['Rabatt', 'discount'],
				['Total', 'after'],
				['Bezahlt', 'paid'],
				['Rundung', 'rounding'],
				['Gespart', 'saved'],
				['Verbrauch', 'consumption'],
				['Tankstelle', 'place']
			])
		);
		expect(columns.map(({ use }) => use)).toEqual([
			'date',
			'odometer',
			'trip_a',
			'volume',
			'price_per_l',
			'coupon_per_l',
			// Exactly litres x (price - discount), beside the rounded one that was paid.
			'calculated',
			'paid',
			'calculated',
			'calculated',
			'calculated',
			'station'
		]);
		expect(columns.every(({ certain }) => certain)).toBe(true);
	});

	it('tells the amount before the discount from the one after it, whatever they are called', () => {
		const rest: [string, string][] = [
			['Datum', 'day'],
			['L', 'litres'],
			['Preis', 'price'],
			['Rabatt', 'discount']
		];
		expect(uses([...rest, ['Total', 'after']]).at(-1)).toBe('paid');
		expect(uses([...rest, ['Bezahlt', 'before'], ['Brutto', 'after']]).slice(-2)).toEqual([
			'calculated',
			'paid'
		]);
	});

	it('recognises columns without any name', () => {
		expect(
			uses([
				['', 'number'],
				['', 'day'],
				['', 'price'],
				['', 'reading'],
				['', 'after'],
				['', 'km'],
				['', 'litres'],
				['', 'discount'],
				['', 'netPrice'],
				['', 'consumption']
			])
		).toEqual([
			'off',
			'date',
			'price_per_l',
			'odometer',
			'paid',
			'trip_a',
			'volume',
			'coupon_per_l',
			'calculated',
			'calculated'
		]);
	});

	it('without a price per litre: litres x discount lies between the two amounts', () => {
		expect(
			uses([
				['Datum', 'day'],
				['Liter', 'litres'],
				['Rabatt', 'discount'],
				['Total', 'before'],
				['Betrag', 'paid']
			])
		).toEqual(['date', 'volume', 'coupon_per_l', 'pump_total', 'paid']);
	});

	it('is not sure of a name the values contradict, nor of a single amount beside a discount', () => {
		const wrong = matchColumns(
			sheetOf([
				['Datum', 'day'],
				['Liter', 'litres'],
				['Preis', 'price'],
				['Rabatt', 'discount'],
				['Total', 'after'],
				['Endpreis', 'number']
			])
		);
		expect(wrong.columns.at(-2)).toMatchObject({ use: 'paid', certain: true });
		expect(wrong.columns.at(-1)).toMatchObject({ use: 'off' });
		const alone = matchColumns(
			sheetOf([
				['Datum', 'day'],
				['Liter', 'litres'],
				['Rabatt', 'discount'],
				['Total', 'after']
			])
		);
		expect(alone.columns.slice(2)).toMatchObject([
			{ use: 'coupon_per_l', certain: false },
			{ use: 'paid', certain: false }
		]);
	});

	it('takes "Preis" for the whole amount when it is as large as one, and asks', () => {
		const { columns } = matchColumns(
			sheetOf([
				['Datum', 'day'],
				['Liter', 'litres'],
				['Preis', 'paid']
			])
		);
		expect(columns[2]).toMatchObject({ use: 'paid', certain: false });
	});

	it('does not let the lines below the table disturb', () => {
		const rows = STOPS.map((_, i) =>
			['day', 'reading', 'litres', 'price', 'paid'].map((name) => COLUMNS[name](i))
		);
		const sums: Value[][] = [
			[],
			['Mittel', null, 12.2, 1.84, 22],
			['Saison 2026', 2012, 85, null, 154]
		];
		const sheet = openSheet(table([['Datum', 'km', 'Liter', 'Preis', 'Total'], ...rows, ...sums]));
		expect(matchColumns(sheet).columns.map(({ use }) => use)).toEqual([
			'date',
			'odometer',
			'volume',
			'price_per_l',
			'paid'
		]);
	});

	it('reads texts with decimal commas, newest first', () => {
		const comma = (value: Value) =>
			typeof value === 'number' ? value.toFixed(3).replace('.', ',') : value;
		const rows = STOPS.map((stop, i) => [
			stop[0].split('-').reverse().join('.'),
			String(COLUMNS.reading(i)),
			...['litres', 'price', 'discount', 'paid'].map((name) => comma(COLUMNS[name](i)))
		]).reverse();
		const sheet = openSheet(table([['a', 'b', 'c', 'd', 'e', 'f'], ...rows]));
		expect(matchColumns(sheet).columns.map(({ use }) => use)).toEqual([
			'date',
			'odometer',
			'volume',
			'price_per_l',
			'coupon_per_l',
			'paid'
		]);
	});
});

describe('reviewColumns', () => {
	const slashes = (days: string[]) =>
		openSheet(
			table([['Date', 'Litres', 'Total', 'Full tank'], ...days.map((day) => [day, 40, 70, 'yes'])])
		);

	it('asks for the order of day and month only when nothing says it', () => {
		const open = slashes(['3/4/2026', '5/6/2026']);
		expect(reviewColumns(open, matchColumns(open))).toEqual({
			missing: ['odometer'],
			questions: ['day_or_month'],
			dateOrder: null
		});
		const told = slashes(['3/4/2026', '5/16/2026']);
		expect(reviewColumns(told, matchColumns(told))).toMatchObject({
			questions: [],
			dateOrder: 'mdy'
		});
	});

	it('follows a correction: a field has one column', () => {
		const sheet = slashes(['3/14/2026', '5/6/2026']);
		const match = setUse(matchColumns(sheet), 1, 'paid');
		expect(match.columns.map(({ use }) => use)).toEqual(['date', 'paid', 'off', 'full_tank']);
		expect(reviewColumns(sheet, match).missing).toEqual(['volume', 'odometer']);
		const without = setUse(match, 3, 'off');
		expect(reviewColumns(sheet, without).questions).toEqual(['full_tank']);
	});
});

describe('openSheet', () => {
	it('finds the header below a title, and takes another row when told', () => {
		const rows: Value[][] = [
			['Mein Roller'],
			[],
			['Datum', 'km', 'Liter'],
			['2026-01-04', 5000, "'-"],
			['2026-01-17', 5262, 11]
		];
		const sheet = openSheet(table(rows));
		expect(sheet.headerRow).toBe(2);
		expect(sheet.columns.map(({ header }) => header)).toEqual(['Datum', 'km', 'Liter']);
		expect(openSheet(table(rows), 3).headerRow).toBe(3);
		expect(openSheet(table(rows.slice(3))).headerRow).toBeNull();
	});

	it.each(['-', '–', "'-", ' - ', '--', 'n/a', 'N/A', ' '])(
		'takes "%s" for an empty cell',
		(dash) => {
			expect(
				openSheet(
					table([
						['a', 'b'],
						['2026-01-04', dash]
					])
				).rows[1][1]
			).toBeNull();
		}
	);

	it("removes the ' in front of a text, and nothing else", () => {
		const { rows } = openSheet(
			table([
				['a', 'b'],
				["'Dorf", '-5 Grad']
			])
		);
		expect(rows[1]).toEqual([
			{ kind: 'text', text: 'Dorf' },
			{ kind: 'text', text: '-5 Grad' }
		]);
	});

	it('knows miles', () => {
		expect(
			openSheet(
				table([
					['Date', 'Miles'],
					['2026-01-04', 10]
				])
			).imperial
		).toBe(true);
	});

	it('names a vehicle after its sheet, but not after "Tabelle1"', () => {
		const names = ['Roller', 'Sheet1', 'Tabelle1', 'Tabelle 2', 'Blatt', 'Tabelle Roller'];
		expect(names.map((name) => vehicleName({ name }))).toEqual([
			'Roller',
			'',
			'',
			'',
			'',
			'Tabelle Roller'
		]);
	});

	it('knows sheets with the same columns', () => {
		const rows = (header: string) =>
			openSheet(
				table([
					[header, 'km'],
					['2026-01-04', 10]
				])
			);
		expect(sameColumns(rows('Datum'), rows('Datum'))).toBe(true);
		expect(sameColumns(rows('Datum'), rows('Tag'))).toBe(false);
	});
});
