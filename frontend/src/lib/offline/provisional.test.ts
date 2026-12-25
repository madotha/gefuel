import { describe, expect, it } from 'vitest';
import type { VehicleSummary } from '#lib/api/client.ts';
import { checkStop, valuesOfBody } from '#lib/stops/form.ts';
import { mergeStops, purchaseOf, waitingStops, withWaiting } from './provisional.ts';
import type { OutboxEntry } from './store.ts';
import { newEntry, stopFor } from './testing.ts';

const entry = (
	body: Partial<OutboxEntry['body']>,
	more: Partial<OutboxEntry> = {}
): OutboxEntry => ({
	...newEntry({ body }),
	state: 'waiting',
	failure: null,
	unanswered: false,
	rev: 1,
	...more
});
const day = (n: string) => ({ occurred_at: `2026-03-${n}T10:00:00+01:00` });
const stored = (body: Partial<OutboxEntry['body']>) => stopFor(entry(body).body);

describe('a waiting stop on the screen', () => {
	it('is calculated like the server does it', () => {
		const [{ stop, rated }] = waitingStops(
			[
				entry({
					price_entry: 'unit',
					pump_total: null,
					pump_price_per_l: '1.859',
					volume_l: '42.2',
					coupon_per_l: '0.05'
				})
			],
			null
		);
		expect(stop).toMatchObject({
			pump_total: '78.45',
			pump_price_per_l: '1.859',
			paid_total: '76.34',
			paid_total_vehicle: '76.34',
			local_date: '2026-03-08'
		});
		expect(rated).toBe(true);
	});

	it('has a provisional consumption since the last full tank, over partial and other waiting stops', () => {
		const known = {
			stops: [
				stored({ ...day('02'), is_full: false, volume_l: '10', odometer_km: '1200' }),
				stored({ ...day('01'), odometer_km: '1000' })
			],
			more: true
		};
		const [last, first] = waitingStops(
			[
				entry({ ...day('03'), volume_l: '20', odometer_km: '1500' }),
				entry({ ...day('04'), volume_l: '14', odometer_km: '1700' })
			],
			known
		);
		expect(first).toMatchObject({
			measured: true,
			stop: { consumption: { state: 'known', l_per_100km: '6.00' } }
		});
		expect(last.stop.consumption).toEqual({ state: 'known', l_per_100km: '7.00' });
	});

	it('claims none when the last full tank is not on this device', () => {
		const partial = stored({ ...day('02'), is_full: false });
		const waiting = [entry(day('03'))];
		expect(waitingStops(waiting, { stops: [partial], more: true })[0].measured).toBe(false);
		expect(waitingStops(waiting, null)[0].measured).toBe(false);
		expect(waitingStops(waiting, { stops: [partial], more: false })[0]).toMatchObject({
			measured: true,
			stop: { consumption: { state: 'none' } }
		});
	});

	it('counts from a purchase with a full tank, when the first stop is known here', () => {
		const purchase = purchaseOf({ purchase_full_tank: true, purchase_odometer_km: '1000' });
		const waiting = [entry({ ...day('03'), volume_l: '20', odometer_km: '1250' })];
		const of = (more: boolean) =>
			waitingStops(waiting, { stops: [], more }, purchase)[0].stop.consumption;
		expect(of(false)).toEqual({ state: 'known', l_per_100km: '8.00' });
		expect(of(true).state).toBe('none');
		expect(purchaseOf({ purchase_full_tank: false, purchase_odometer_km: '1000' })).toBeNull();
		expect(purchaseOf({ purchase_full_tank: true, purchase_odometer_km: null })).toBeNull();
	});

	it('another currency without a rate: the server finds it', () => {
		expect(waitingStops([entry({ currency: 'EUR' })], null)[0].rated).toBe(false);
		expect(waitingStops([entry({ currency: 'EUR', fx_rate: '0.94' })], null)[0]).toMatchObject({
			rated: true,
			stop: { paid_total: '74.10', paid_total_vehicle: '69.65' }
		});
	});

	it('stands among the stored ones where it belongs in time, and never twice', () => {
		const [a, b] = [stored(day('09')), stored(day('01'))];
		const between = entry(day('05'));
		const arrived = entry(day('01'), { id: b.id });
		arrived.body.id = b.id;
		const merge = (...entries: OutboxEntry[]) => mergeStops([a, b], waitingStops(entries, null));
		expect(merge(between, arrived).map(({ id }) => id)).toEqual([a.id, between.id, b.id]);
		expect(merge(arrived)[1]).toBe(b);
		expect(merge({ ...arrived, state: 'refused' })[1]).not.toBe(b);
	});

	it('its reading is the last one for the next stop, unless it was refused', () => {
		const summary = {
			last_stop: stored(day('01')),
			last_odometer: { ...day('01'), odometer_km: '48215', stop_id: 'x' }
		} as VehicleSummary;
		const next = entry({ ...day('05'), odometer_km: '48800' });
		expect(withWaiting(summary, waitingStops([next], null))).toMatchObject({
			last_stop: { id: next.id },
			last_odometer: { odometer_km: '48800' }
		});
		const refused = waitingStops([{ ...next, state: 'refused' }], null);
		expect(withWaiting(summary, refused)).toBe(summary);
	});
});

describe('a refused stop in the form', () => {
	it('saved again without a change is the same request', () => {
		const at = '2026-03-08T14:30:27+01:00';
		const values = {
			...valuesOfBody(newEntry().body, 'CHF'),
			coupon: true,
			coupon_per_l: '0.05',
			currency: 'EUR',
			fx_rate: '0.94',
			paid_total: '70',
			fuel_type: 'other',
			fuel_type_other: 'E85',
			station_name: 'Hauptstrasse',
			station_lat: '47.1',
			station_lon: '8.2',
			station_osm_id: 'way/2',
			tags: 'Ferien, Winter',
			note: 'Zeile 1\nZeile 2'
		};
		const context = { vehicleCurrency: 'CHF', now: new Date('2026-03-09T00:00:00Z'), exactAt: at };
		const { body } = checkStop(values, context);
		if (!body) throw new Error('refused');
		expect(checkStop(valuesOfBody(body, 'CHF'), context).body).toEqual(body);
		expect(body.occurred_at).toBe(at);
	});
});
