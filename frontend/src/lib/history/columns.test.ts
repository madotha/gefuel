import { describe, expect, it } from 'vitest';
import { columns, columnsFor, visibleColumns } from './columns.ts';

const keys = (room: number, longest = {}) => visibleColumns(room, longest).map(({ key }) => key);
const all = columns.map(({ key }) => key);

describe('the columns of the table', () => {
	it('leave in their order: the odometer, then the price per litre, and no other', () => {
		expect(keys(1100)).toEqual(all);
		expect(keys(660)).toEqual(all.filter((key) => key !== 'odometer'));
		const least = all.filter((key) => key !== 'odometer' && key !== 'price');
		expect(keys(580)).toEqual(least);
		expect(keys(200)).toEqual(least);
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
