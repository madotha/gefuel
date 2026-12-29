import type { ListedStation, Motorway } from '#lib/api/client.ts';
import type { Spot } from '#lib/map/spots.ts';

/** On the motorway or off it. "All" also holds the stations of which the map does not tell. */
export type MotorwayChoice = 'all' | Motorway;

export const isMotorwayChoice = (value: string | null): value is MotorwayChoice =>
	value === 'all' || value === 'on' || value === 'off';

/** Null: nobody knows. Also for what an earlier release has stored on the device, or an older server sends. */
export const motorwayOf = ({ map, station }: Spot): Motorway | null =>
	(map ? map.motorway : (station as Partial<ListedStation> | null)?.motorway) ?? null;

export const matching = (spots: Spot[], choice: MotorwayChoice): Spot[] =>
	choice === 'all' ? spots : spots.filter((spot) => motorwayOf(spot) === choice);

/** What the server is asked for: nothing for "all", which an older one would refuse. */
export const asked = (choice: MotorwayChoice): Motorway | undefined =>
	choice === 'all' ? undefined : choice;
