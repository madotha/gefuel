import { describe, expect, it } from 'vitest';
import type { MapStation, Station } from '#lib/api/client.ts';
import {
	addressOf,
	areaAround,
	areaOf,
	closest,
	lastPlace,
	mapName,
	merge,
	otherMapName,
	spotName,
	valuesOfSpot
} from './spots.ts';

const own = (values: Partial<Station>): Station => ({
	name: 'Dorfpumpe',
	lat: '10',
	lon: '20',
	visits: 1,
	last_stop_id: 'a-stop',
	last_visit: '2026-01-01',
	osm_id: null,
	last_price_per_l: '1.740',
	last_currency: 'CHF',
	...values
});
const map = (values: Partial<MapStation>): MapStation => ({
	osm_id: 'node/1',
	name: 'Alpha Fuel',
	lat: '10',
	lon: '20',
	country: 'CH',
	own: null,
	...values
});

describe('merge', () => {
	it('shows a station with the same ID once, under the own name', () => {
		const mine = own({ osm_id: 'node/1' });
		const spots = merge(
			[mine],
			[map({ own: { same: true, station: mine } }), map({ osm_id: 'node/2' })]
		);
		expect(spots.map(spotName)).toEqual(['Dorfpumpe', 'Alpha Fuel']);
		expect(spots[0].close).toBeNull();
		expect(otherMapName(spots[0])).toBe('Alpha Fuel');
		expect(otherMapName(spots[1])).toBeNull();
	});

	it('shows an old own station and the one beside it as one, to be asked about', () => {
		const mine = own({});
		// The server sends a copy of it.
		const beside = { same: false, station: { ...mine } };
		const spots = merge([mine], [map({ own: beside }), map({ osm_id: 'node/2', own: beside })]);
		expect(spots.map(({ key, close }) => [key, close?.name])).toEqual([
			['node/1', 'Dorfpumpe'],
			['node/2', 'Dorfpumpe']
		]);
		expect(spots[0].station).toBe(mine);
		// The second one is only the map's: the own station has one pin.
		expect(spots.map((spot) => spot.station?.name)).toEqual(['Dorfpumpe', undefined]);
		// Nobody has said that it is the same: its name in the map is not offered.
		expect(otherMapName(spots[0])).toBeNull();
	});

	it('leaves out own stations without a place', () => {
		expect(merge([own({ lat: null, lon: null })], [])).toEqual([]);
	});
});

it('takes a station over with its ID, and with another name when one is given', () => {
	const [spot] = merge([], [map({})]);
	expect(valuesOfSpot(spot)).toEqual({
		station_name: 'Alpha Fuel',
		station_lat: '10',
		station_lon: '20',
		station_osm_id: 'node/1'
	});
	expect(valuesOfSpot(spot, ' Dorfpumpe ').station_name).toBe('Dorfpumpe');
	expect(valuesOfSpot(spot, 'x'.repeat(120)).station_name).toHaveLength(100);
	const [mine] = merge([own({})], []);
	expect(valuesOfSpot(mine).station_osm_id).toBe('');
});

it('names and addresses a station as well as the map can', () => {
	expect(mapName(map({ name: null, nearby: 'Musterwil' }))).toBe('Tankstelle Musterwil');
	expect(mapName(map({ name: null }))).toBe('Tankstelle');
	expect(addressOf(map({ street: 'Weg 1', postcode: '1234', town: 'Musterwil' }))).toBe(
		'Weg 1, 1234 Musterwil'
	);
	expect(addressOf(map({ nearby: 'Musterwil' }))).toBe('bei Musterwil');
	expect(addressOf(null)).toBe('');
});

it('finds the known station a pin may be, up to 100 m away', () => {
	const spots = merge([], [map({}), map({ osm_id: 'node/2', lat: '10.0005' })]);
	expect(closest(spots, { lat: '10.0004', lon: '20' })?.key).toBe('node/2');
	expect(closest(spots, { lat: '10.002', lon: '20' })).toBeNull();
	expect(closest([], { lat: '10', lon: '20' })).toBeNull();
});

it('starts at the newest station with a place', () => {
	const stations = [
		own({ lat: '1' }),
		own({ lat: '2', last_visit: '2026-03-01' }),
		own({ lat: null, lon: null, last_visit: '2026-04-01' })
	];
	expect(lastPlace(stations)).toEqual({ lat: '2', lon: '20' });
	expect(lastPlace([])).toBeNull();
});

it('asks for areas the server takes', () => {
	expect(areaOf(46.1234567, 7, 47, 8)).toEqual({
		south: '46.123457',
		west: '7',
		north: '47',
		east: '8'
	});
	expect(areaOf(40, 7, 47, 8)).toBeNull();
	expect(areaOf(-95, -185, -89, -179)).toMatchObject({ south: '-90', west: '-180' });
	const around = areaAround({ lat: '60', lon: '10' }, 11.12);
	expect(around).toEqual({ south: '59.9', west: '9.8', north: '60.1', east: '10.2' });
});
