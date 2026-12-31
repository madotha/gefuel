import { describe, expect, it } from 'vitest';
import type { Station } from '#lib/api/client.ts';
import {
	distanceM,
	distanceText,
	EXACT_M,
	judge,
	nearest,
	NEARBY_M,
	SAME_TIME_MS
} from './nearby.ts';

const HERE = { lat: '30', lon: '40' };
const station = (name: string, lat: string | null, lon: string | null = '40'): Station => ({
	name,
	lat,
	lon: lat === null ? null : lon,
	visits: 1,
	last_stop_id: 'a-stop',
	last_visit: '2026-12-12',
	last_price_per_l: '1.740',
	last_currency: 'CHF'
});
const names = (stations: Station[], from = HERE) =>
	nearest(stations, from).map(({ station: { name } }) => name);

describe('the distance', () => {
	it('is about 111.2 km for a degree of latitude, and half of that for one of longitude at 60 degrees', () => {
		expect(distanceM(HERE, HERE)).toBe(0);
		expect(distanceM(HERE, { lat: '31', lon: '40' })).toBeCloseTo(111_195, -1);
		const east = distanceM({ lat: '60', lon: '10' }, { lat: '60', lon: '10.01' });
		expect(east).toBeGreaterThan(555);
		expect(east).toBeLessThan(557);
	});

	it('takes the short way over the 180th meridian', () => {
		const metres = distanceM({ lat: '0', lon: '179.995' }, { lat: '0', lon: '-179.995' });
		expect(metres).toBeCloseTo(1112, 0);
	});

	it('reads in tens of metres, from a kilometre on in kilometres, as the region writes numbers', () => {
		expect(distanceText(0, 'de-DE')).toBe('0 m');
		expect(distanceText(123, 'de-DE')).toBe('120 m');
		expect(distanceText(994, 'de-DE')).toBe('990 m');
		expect(distanceText(996, 'de-DE')).toBe('1,0 km');
		expect(distanceText(1312, 'de-DE')).toBe('1,3 km');
		expect(distanceText(1312, 'en-GB')).toBe('1.3 km');
	});
});

describe('the stations nearby', () => {
	it('come nearest first, five at most, and only with a place', () => {
		const found = [
			station('F', '30.006'),
			station('Without', null),
			station('C', '30.003'),
			station('A', '29.999'),
			station('E', '30.005'),
			station('B', '30.002'),
			station('D', '29.996')
		];
		expect(names(found)).toEqual(['A', 'B', 'C', 'D', 'E']);
		expect(names([])).toEqual([]);
	});

	it('end at five kilometres', () => {
		const inside = station('Inside', '30.04496');
		const outside = station('Outside', '30.04498');
		expect(distanceM(HERE, { lat: '30.04496', lon: '40' })).toBeLessThan(NEARBY_M);
		expect(distanceM(HERE, { lat: '30.04498', lon: '40' })).toBeGreaterThan(NEARBY_M);
		expect(names([outside, inside])).toEqual(['Inside']);
	});
});

describe("whether the phone's place is the stop's", () => {
	const at = new Date('2026-12-22T12:00').getTime();

	it('needs a location exact to 200 m', () => {
		expect(judge({ accuracy: EXACT_M, at }, '2026-12-22T12:00')).toBe('ok');
		expect(judge({ accuracy: EXACT_M + 0.1, at }, '2026-12-22T12:00')).toBe('inexact');
		expect(judge({ accuracy: NaN, at }, '2026-12-22T12:00')).toBe('inexact');
	});

	it('needs a stop within an hour of the location, before or after', () => {
		const place = { accuracy: 10, at };
		expect(judge(place, '2026-12-22T11:00')).toBe('ok');
		expect(judge(place, '2026-12-22T13:00')).toBe('ok');
		expect(judge(place, '2026-12-22T10:59')).toBe('time');
		expect(judge(place, '2026-12-22T13:01')).toBe('time');
		expect(judge({ ...place, at: at + 1 }, '2026-12-22T11:00')).toBe('time');
		expect(judge(place, '')).toBe('time');
		expect(SAME_TIME_MS).toBe(3_600_000);
	});
});
