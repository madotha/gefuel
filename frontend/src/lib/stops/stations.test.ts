import { describe, expect, it } from 'vitest';
import type { Station } from '#lib/api/client.ts';
import { countText, nameKey, pick, typeName, visitsText } from './stations.ts';

const station = (overrides: Partial<Station> = {}): Station => ({
	name: 'Alpha Fuel',
	lat: '47.002',
	lon: '8.0005',
	visits: 3,
	last_stop_id: 'a-stop',
	last_visit: '2026-12-12',
	osm_id: null,
	last_price_per_l: '1.740',
	last_currency: 'CHF',
	...overrides
});

describe('the name of a station', () => {
	it('ignores case and repeated spaces like the server', () => {
		expect(nameKey('  Alpha   Fuel ')).toBe('alpha fuel');
		expect(nameKey('ALPHA FUEL')).toBe(nameKey('alpha fuel'));
		expect(nameKey('')).toBe('');
	});
});

describe('picking a station', () => {
	it('takes the name and the place', () => {
		expect(pick(station())).toEqual({
			station_name: 'Alpha Fuel',
			station_lat: '47.002',
			station_lon: '8.0005',
			station_osm_id: ''
		});
		expect(pick(station({ osm_id: 'node/1' })).station_osm_id).toBe('node/1');
	});

	it('takes only the name of a station without a place', () => {
		expect(pick(station({ lat: null, lon: null }))).toEqual({
			station_name: 'Alpha Fuel',
			station_lat: '',
			station_lon: '',
			station_osm_id: ''
		});
	});
});

describe('typing a name', () => {
	const picked = pick(station({ osm_id: 'node/1' }));
	const key = nameKey('Alpha Fuel');

	it('drops the place of another name', () => {
		expect(typeName(picked, 'Alpha Fue', key)).toEqual({
			station_name: 'Alpha Fue',
			station_lat: '',
			station_lon: '',
			station_osm_id: ''
		});
		expect(typeName(picked, 'Beta', key).station_lat).toBe('');
	});

	it('keeps the place while the name stays the same station', () => {
		expect(typeName(picked, 'alpha  FUEL ', key)).toEqual({
			...picked,
			station_name: 'alpha  FUEL '
		});
	});

	it('drops both when the field is emptied', () => {
		for (const typed of ['', '   ']) {
			expect(typeName(picked, typed, key)).toEqual({
				station_name: typed,
				station_lat: '',
				station_lon: '',
				station_osm_id: ''
			});
		}
		expect(typeName(picked, '', null).station_lat).toBe('');
	});

	it('treats a name without any place as only a name', () => {
		expect(
			typeName({ ...picked, station_lat: '', station_lon: '', station_osm_id: '' }, 'Beta', null)
		).toEqual({
			station_name: 'Beta',
			station_lat: '',
			station_lon: '',
			station_osm_id: ''
		});
	});
});

describe('the texts of a suggestion', () => {
	it('names visits and the last date, so equal names differ', () => {
		expect(visitsText(station({ visits: 1 }))).toMatch(/^(Einmal besucht|Visited once)/);
		expect(visitsText(station())).toMatch(/3/);
		expect(visitsText(station())).not.toBe(visitsText(station({ last_visit: '2026-01-02' })));
		expect(countText(1)).not.toBe(countText(5));
		expect(countText(5)).toMatch(/5/);
	});
});
