import { expect, it } from 'vitest';
import type { Station } from '#lib/api/client.ts';
import { lastPriceText, priceText } from './texts.ts';

const station: Station = {
	name: 'Dorfpumpe',
	lat: '10',
	lon: '20',
	visits: 2,
	last_stop_id: 'a-stop',
	last_visit: '2026-01-31',
	osm_id: null,
	last_price_per_l: '1.740',
	last_currency: 'EUR',
	last_fuel_type: null,
	last_fuel_type_other: null
};

it('names the fuel only when it was not that of the vehicle', () => {
	expect(priceText(station)).toMatch(/^1[.,]740 EUR\/[Ll]$/);
	expect(priceText({ ...station, last_fuel_type: 'other', last_fuel_type_other: 'E85' })).toMatch(
		/ \(E85\)$/
	);
});

it('gets by with what an earlier release has stored on the device', () => {
	const old: Partial<Station> = { ...station };
	delete old.last_price_per_l;
	expect(priceText(old as Station)).toBeNull();
	expect(lastPriceText(old as Station)).toContain('2');
	expect(lastPriceText(old as Station)).not.toContain('undefined');
});
