import { beforeAll, describe, expect, it } from 'vitest';
import type { StationsStat } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { stationRows, stationsView } from './stations.ts';
import { period } from './testing.ts';

type Station = StationsStat['stations'][number];
const station = (name: string, visits: number, more: Partial<Station> = {}): Station => ({
	name,
	last_stop_id: `stop-${name}`,
	visits,
	volume_l: String(visits * 40),
	paid_total: `${visits * 70}.00`,
	last_visit: '2026-12-20',
	last_price_per_l: '1.749',
	last_price_date: '2026-12-13',
	last_currency: 'EUR',
	last_fuel_type: null,
	last_fuel_type_other: null,
	lat: null,
	lon: null,
	osm_id: null,
	...more
});
const sum = (station_count: number, visits: number) => ({
	station_count,
	visits,
	volume_l: String(visits * 40),
	paid_total: `${visits * 70}.00`
});
const answer = (more: Partial<StationsStat> = {}): StationsStat => ({
	currency: 'CHF',
	period: period({ grain: 'entries', compared: null }),
	// The dearest first, as it was visited most.
	stations: [station('Nord', 9, { last_price_per_l: '1.999' }), station('Süd', 1)],
	totals: sum(2, 10),
	left_out: sum(0, 0),
	stops_without_station: 0,
	...more
});

beforeAll(() => void setLocale('de', { reload: false }));

describe('the page "Fuel stations"', () => {
	it('counts the stations, and the visits and litres they add up to', () => {
		expect(stationsView(answer()).number).toMatchObject({
			value: '2',
			unit: 'Tankstellen',
			base: 'aus 10 Tankstopps, 400,0\u00a0L'
		});
	});

	it('keeps the order of the server, and gives a price only with its date and its own currency', () => {
		expect(stationRows(answer())).toEqual([
			{
				query: '?station=stop-Nord',
				name: 'Nord',
				visits: '9 Besuche',
				sums: '360,0\u00a0L · 630,00\u00a0CHF',
				price: 'Zuletzt 1,999 EUR/L am 13. Dez. 2026'
			},
			{
				query: '?station=stop-S%C3%BCd',
				name: 'Süd',
				visits: '1 Besuch',
				sums: '40,0\u00a0L · 70,00\u00a0CHF',
				price: 'Zuletzt 1,749 EUR/L am 13. Dez. 2026'
			}
		]);
		const free = station('Gratis', 1, { last_price_per_l: null, last_price_date: null });
		expect(stationRows(answer({ stations: [free] }))[0].price).toBe('');
	});

	it('never speaks of cheap', () => {
		const { number, notes, facts } = stationsView(answer());
		expect(JSON.stringify([number, notes, facts])).not.toMatch(/günstig|billig|teuer/i);
	});

	it('says what is not in the list', () => {
		const notes = (more: Partial<StationsStat>) => stationsView(answer(more)).notes.join(' ');
		expect(notes({ left_out: sum(3, 4) })).toContain(
			'3 weitere Tankstellen mit zusammen 4 Tankstopps, 160,0\u00a0L und 280,00\u00a0CHF'
		);
		expect(notes({ left_out: sum(1, 1) })).toContain('1 weitere Tankstelle mit 1 Tankstopp');
		expect(notes({ stops_without_station: 1 })).toContain('1 Tankstopp nennt keine Tankstelle');
		expect(notes({ stops_without_station: 2 })).toContain('2 Tankstopps nennen keine Tankstelle');
		expect(notes({})).not.toMatch(/Nicht in der Liste|keine Tankstelle/);
	});

	it('tells a period without a stop from one whose stops name no station', () => {
		const none = { stations: [], totals: sum(0, 0) };
		expect(stationsView(answer(none))).toMatchObject({ number: null, list: false });
		expect(stationsView(answer(none)).missing).toBe('In diesem Zeitraum gibt es keinen Tankstopp.');
		expect(stationsView(answer({ ...none, stops_without_station: 4 })).missing).toBe(
			'Bei keinem Tankstopp in diesem Zeitraum ist die Tankstelle eingetragen.'
		);
	});
});
