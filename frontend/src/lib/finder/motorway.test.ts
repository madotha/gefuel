import { expect, it } from 'vitest';
import type { ListedStation, MapStation } from '#lib/api/client.ts';
import { merge } from '#lib/map/spots.ts';
import { asked, matching, motorwayOf } from './motorway.ts';

const own = (values: Partial<ListedStation>): ListedStation => ({
	name: 'Dorfpumpe',
	lat: '10',
	lon: '20',
	visits: 1,
	last_stop_id: 'a-stop',
	last_visit: '2026-01-01',
	motorway: null,
	...values
});
const map = (osm_id: string, motorway: MapStation['motorway']): MapStation => ({
	osm_id,
	name: osm_id,
	lat: '10',
	lon: '20',
	country: 'CH',
	own: null,
	motorway
});

it('shows a station nobody can place only among all', () => {
	const spots = merge(
		[
			own({ name: 'typed' }),
			own({ name: 'elsewhere', osm_id: 'node/8', motorway: 'on' }),
			own({ name: 'mine', osm_id: 'node/1', motorway: 'off' })
		],
		[map('node/1', 'off'), map('node/2', 'on'), map('node/3', null)]
	);
	const names = (choice: 'all' | 'on' | 'off') =>
		matching(spots, choice).map(({ key, station }) => station?.name ?? key);
	expect(names('all')).toEqual(['mine', 'typed', 'elsewhere', 'node/2', 'node/3']);
	expect(names('on')).toEqual(['elsewhere', 'node/2']);
	expect(names('off')).toEqual(['mine']);
});

it('gets by with an older server and what an earlier release has stored', () => {
	const before: Partial<MapStation> = map('node/1', 'on');
	const stored: Partial<ListedStation> = own({});
	delete before.motorway;
	delete stored.motorway;
	for (const spot of merge([stored as ListedStation], [before as MapStation]))
		expect(motorwayOf(spot)).toBeNull();
	expect(asked('all')).toBeUndefined();
	expect(asked('on')).toBe('on');
});
