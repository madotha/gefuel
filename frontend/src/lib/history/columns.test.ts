import { describe, expect, it } from 'vitest';
import {
	allColumns,
	chosenWith,
	columns,
	columnsFor,
	fillerOf,
	fillerWidth,
	mostWidth,
	visibleColumns,
	widthOf,
	type ColumnKey
} from './columns.ts';
import { parseWidths } from './widths.ts';

const keys = (room: number, longest = {}) => visibleColumns(room, longest).map(({ key }) => key);
const all = columns.map(({ key }) => key);

describe('the columns of the table', () => {
	it('leave in their order: the odometer, the price per litre, then the station, and no other', () => {
		expect(keys(1100)).toEqual(all);
		expect(keys(660)).toEqual(all.filter((key) => key !== 'odometer'));
		const least = all.filter((key) => key !== 'odometer' && key !== 'price');
		expect(keys(580)).toEqual(least);
		// Before the station is too narrow to read, it leaves: the open sheet names it.
		expect(keys(506)).toEqual(least);
		expect(keys(505)).toEqual(['day', 'litres', 'consumption', 'paid']);
		expect(keys(200)).toEqual(['day', 'litres', 'consumption', 'paid']);
	});

	it('leave earlier when the numbers are long', () => {
		expect(keys(720)).toEqual(all);
		expect(keys(720, { paid: 13, odometer: 9 })).not.toContain('odometer');
	});

	it('stay as they are for fuel, and leave the litres out for costs alone', () => {
		expect(columnsFor('all', false)).toBe(columns);
		expect(columnsFor('fuel', true)).toBe(columns);
		expect(columnsFor('all', true).map(({ key }) => key)).toEqual(all);
		expect(columnsFor('costs', true).map(({ key }) => key)).toEqual(
			all.filter((key) => key !== 'litres' && key !== 'price')
		);
		// Beside an open sheet "What" keeps its room, not the litres.
		const narrow = visibleColumns(450, {}, columnsFor('all', true)).map(({ key }) => key);
		expect(narrow).toEqual(['day', 'station', 'consumption', 'paid']);
	});
});

const keysOf = (shown: readonly { key: ColumnKey }[]) => shown.map(({ key }) => key);

describe('chosen columns', () => {
	it('stand in the order of the table, with the day, and never leave', () => {
		const mine = columnsFor('fuel', false, ['paid', 'odometer', 'price', 'note']);
		expect(keysOf(mine)).toEqual(['day', 'price', 'odometer', 'note', 'paid']);
		expect(visibleColumns(100, {}, mine)).toHaveLength(5);
		expect(keysOf(columnsFor('fuel', false, []))).toEqual(['day']);
	});

	it('change one at a time, from the standard or from the choice', () => {
		expect(chosenWith(null, 'note', true)).toEqual([
			'station',
			'litres',
			'price',
			'odometer',
			'consumption',
			'note',
			'paid'
		]);
		expect(chosenWith(['paid', 'station'], 'paid', false)).toEqual(['station']);
	});

	it('leave out for costs what only fuel stops have, and keep the kind', () => {
		const every = allColumns.map(({ key }) => key).filter((key) => key !== 'day');
		expect(keysOf(columnsFor('costs', true, every))).toEqual([
			'day',
			'station',
			'odometer',
			'consumption',
			'tags',
			'note',
			'paid'
		]);
		expect(keysOf(columnsFor('costs', true, ['paid']))).toEqual(['day', 'consumption', 'paid']);
		expect(keysOf(columnsFor('all', true, ['paid']))).toEqual(['day', 'paid']);
	});

	it('leave the rest of the room to words, in the end to the day', () => {
		expect(fillerOf(columns)).toBe('station');
		expect(fillerOf(columnsFor('fuel', false, ['tags', 'note']))).toBe('note');
		expect(fillerOf(columnsFor('fuel', false, ['paid']))).toBe('day');
	});
});

describe('the width of a column', () => {
	const litres = columns.find(({ key }) => key === 'litres')!;

	it('is never less than its numbers need', () => {
		expect(widthOf(litres, {}, { litres: 200 })).toBe(200);
		expect(widthOf(litres, {}, { litres: 40 })).toBe(66);
		expect(widthOf(litres, { litres: 10 }, { litres: 70 })).toBe(106);
	});

	it('pushes no column out while it is dragged; chosen ones scroll', () => {
		const room = 720;
		const most = mostWidth(litres, room, columns);
		expect(most).toBeGreaterThan(66);
		expect(visibleColumns(room, {}, columns, { litres: most })).toEqual(columns);
		expect(visibleColumns(room, {}, columns, { litres: most + 1 })).not.toEqual(columns);
		expect(mostWidth(litres, room, columnsFor('fuel', false, ['litres']))).toBe(480);
	});

	it('is taken from the station first, unless the columns are chosen', () => {
		const shown = visibleColumns(560, {}, columns);
		const station = shown.find(({ key }) => key === 'station')!;
		expect(fillerWidth(station, 800, shown, false)).toBe(112);
		expect(fillerWidth(station, 480, shown, false)).toBe(0);
		expect(fillerWidth(station, 480, shown, true)).toBe(112);
	});

	it('is read from the device without anything that is no width', () => {
		expect(parseWidths('{"litres":120,"new":90,"paid":"9","note":-4,"day":9999}')).toEqual({
			litres: 120,
			new: 90
		});
		for (const nothing of [null, '', '[', 'null', '7']) expect(parseWidths(nothing)).toEqual({});
	});
});
