import { describe, expect, it } from 'vitest';
import type { MapStation, Station } from '#lib/api/client.ts';
import { merge, type Spot } from '#lib/map/spots.ts';
import {
	boxAround,
	coarseView,
	holds,
	inside,
	isThere,
	nearby,
	ownFirst,
	rounded
} from './point.ts';

const HERE = { lat: '47.123456', lon: '8.654321' };

const middle = (low: string, high: string) => (Number(low) + Number(high)) / 2;

describe('what the server learns of the location', () => {
	it('is the point with two decimals, also as the middle of the area around it', () => {
		expect(rounded(HERE)).toEqual({ lat: '47.12', lon: '8.65' });
		expect(rounded({ lat: '-0.001', lon: '-179.996' })).toEqual({ lat: '0', lon: '-180' });
		for (const km of [15, 60, 250]) {
			const { south, west, north, east } = boxAround(HERE, km);
			expect(middle(south, north)).toBeCloseTo(47.12, 5);
			expect(middle(west, east)).toBeCloseTo(8.65, 5);
			// The most the server takes.
			expect(Number(north) - Number(south)).toBeLessThanOrEqual(6);
			expect(Number(east) - Number(west)).toBeLessThanOrEqual(6);
		}
	});

	it('is no more exact when the map stands on it, however near', () => {
		const view = { south: '47.122956', west: '8.653821', north: '47.123956', east: '8.654821' };
		const asked = coarseView(view);
		expect(asked).toEqual({ south: '47.12', west: '8.65', north: '47.13', east: '8.66' });
		expect(asked && inside(view, asked)).toBe(true);
		expect(asked && inside(asked, view)).toBe(false);
		expect(holds(view, { lat: view.south, lon: view.east })).toBe(true);
		expect(holds(view, { lat: '0', lon: view.east })).toBe(false);
		expect(coarseView({ south: '40', west: '1', north: '45.999', east: '7.001' })).toBeNull();
	});
});

/** Stations north of the place, this many kilometres away. */
const at = (km: number) => ({ lat: String(47 + km / 111.2), lon: '8' });
const PLACE = { lat: '47', lon: '8' };
const own = (name: string, km: number): Station => ({
	name,
	...at(km),
	visits: 1,
	last_stop_id: 'a-stop',
	last_visit: '2026-01-01',
	osm_id: null,
	last_price_per_l: '1.740',
	last_currency: 'CHF',
	last_fuel_type: null,
	last_fuel_type_other: null
});
const other = (id: string, km: number): MapStation => ({
	osm_id: id,
	name: id,
	country: 'CH',
	own: null,
	...at(km)
});
const names = (spots: Spot[]) => spots.map(({ station, map }) => station?.name ?? map?.name);

it('lists what is as near as the search went, and three own ones before it', () => {
	const spots = merge(
		[own('A', 1), own('B', 2), own('C', 3), own('D', 4), own('Far', 40)],
		[other('X', 2.5)]
	).sort((a, b) => Number(a.at.lat) - Number(b.at.lat));
	const near = nearby(spots, PLACE, 15);
	expect(names(near)).toEqual(['A', 'B', 'X', 'C', 'D']);
	expect(names(ownFirst(near))).toEqual(['A', 'B', 'C']);
	expect(names(nearby(spots, PLACE, 60))).toContain('Far');
});

it('says that one is there only from close by, and when the location is exact enough', () => {
	const [spot] = merge([own('A', 0.25)], []);
	expect(isThere(spot, PLACE, 20)).toBe(true);
	expect(isThere(spot, PLACE, 900)).toBe(false);
	expect(isThere(spot, null, null)).toBe(false);
	expect(isThere(merge([own('B', 0.35)], [])[0], PLACE, 20)).toBe(false);
});
