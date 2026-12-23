import { describe, expect, it } from 'vitest';
import { columns, visibleColumns } from './columns.ts';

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
});
