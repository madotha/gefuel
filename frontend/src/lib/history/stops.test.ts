import { describe, expect, it } from 'vitest';
import type { FuelStop } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import {
	byMonth,
	formatConsumption,
	formatDay,
	formatExact,
	formatLitres,
	formatMonth,
	noConsumption,
	stopCount,
	stopStatus
} from './stops.ts';

const stop = (over: Partial<FuelStop>): FuelStop =>
	({
		id: 'a',
		local_date: '2026-12-12',
		is_full: true,
		missed_previous: false,
		odometer_km: '1000',
		consumption: { state: 'none', l_per_100km: null },
		...over
	}) as FuelStop;

describe('formats', () => {
	it('keeps the decimals of an amount and groups thousands', () => {
		expect(formatExact('80.90', 'de-DE')).toBe('80,90');
		expect(formatExact('5224', 'de-DE')).toBe('5.224');
		expect(formatExact('1.850', 'en-GB')).toBe('1.850');
	});
	it('shows litres with two or three decimals', () => {
		expect(formatLitres('42', 'en-GB')).toBe('42.00');
		expect(formatLitres('42.2', 'en-GB')).toBe('42.20');
		expect(formatLitres('42.205', 'en-GB')).toBe('42.205');
	});
	it('shows consumption with one decimal, rounded half up', () => {
		expect(formatConsumption('7.00', 'en-GB')).toBe('7.0');
		expect(formatConsumption('6.85', 'en-GB')).toBe('6.9');
		expect(formatConsumption('6.84', 'de-DE')).toBe('6,8');
	});
	it('shows dates as entered, whatever the time zone of the reader', () => {
		expect(formatDay('2026-12-12', 'de-DE')).toBe('Sa., 12. Dez.');
		expect(formatMonth('2026-12', 'en-GB')).toBe('December 2026');
	});
});

describe('byMonth', () => {
	it('groups by the local date, newest first, with the totals of the server', () => {
		const totals = [
			{ month: '2026-12', stop_count: 9, paid_total: '700.00' },
			{ month: '2026-10', stop_count: 1, paid_total: '50.00' }
		];
		const groups = byMonth(
			[
				stop({ id: 'c' }),
				stop({ id: 'b', local_date: '2026-12-01' }),
				stop({ id: 'a', local_date: '2026-10-31' })
			],
			totals
		);
		expect(groups.map((g) => [g.month, g.stops.map((s) => s.id), g.total?.stop_count])).toEqual([
			['2026-12', ['c', 'b'], 9],
			['2026-10', ['a'], 1]
		]);
	});
	it('shows a month once when time zones mix the dates, and without a total it does not know', () => {
		const groups = byMonth(
			[
				stop({ id: 'c', local_date: '2026-12-01' }),
				stop({ id: 'b', local_date: '2026-11-30' }),
				stop({ id: 'a', local_date: '2026-12-01' })
			],
			[]
		);
		expect(groups.map((g) => [g.month, g.stops.length, g.total])).toEqual([
			['2026-12', 2, null],
			['2026-11', 1, null]
		]);
	});
});

describe('consumption or the reason why there is none', () => {
	it('names the value or one reason', () => {
		void setLocale('de', { reload: false });
		const none = { state: 'none', l_per_100km: null } as const;
		const without = { state: 'void', l_per_100km: null } as const;
		const cases: [Partial<FuelStop>, string][] = [
			[{ is_full: false, consumption: none }, 'Teilfüllung'],
			[{ is_full: false, missed_previous: true, consumption: none }, 'Teilfüllung'],
			[{ odometer_km: null, consumption: none }, 'km-Stand unbekannt'],
			[{ consumption: none }, 'Erste Volltankung'],
			[{ consumption: without, missed_previous: true }, 'Stopp davor fehlt'],
			[{ consumption: without }, 'Nicht messbar']
		];
		for (const [over, text] of cases) {
			expect(stopStatus(stop(over))).toEqual({ kind: 'partial', text });
			expect(noConsumption(stop(over))?.text).not.toBe('');
		}
		const known = stop({ consumption: { state: 'known', l_per_100km: '7.00' } });
		expect(noConsumption(known)).toBeNull();
		expect(stopStatus(known).kind).toBe('value');
		expect(stopStatus(known).text).toMatch(/^7[.,]0 L\/100 km$/);
		expect(stopCount(1)).toBe('1 Stopp');
		expect(stopCount(2)).toBe('2 Stopps');
	});
});
