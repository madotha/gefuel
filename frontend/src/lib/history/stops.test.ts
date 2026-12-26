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
	monthHead,
	noConsumption,
	priceSteps,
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

describe('priceSteps', () => {
	const rows = (paid_total: string, coupon_per_l: string | null = null, currency = 'CHF') => {
		setLocale('de', { reload: false });
		const price = { volume_l: '25', pump_total: '50.00', currency };
		return priceSteps({ ...price, coupon_per_l, paid_total }).map(({ label, hint, amount }) =>
			`${label} ${amount}: ${hint}`.replaceAll(',', '.').replaceAll('\u2212', '-')
		);
	};
	const less = 'Weniger bezahlt als der effektive Preis';
	const more = 'Mehr bezahlt als der effektive Preis';

	it('names the discount, and the effective price only when something else was paid', () => {
		expect(rows('50.00')).toEqual([]);
		expect(rows('49.00', '0.04')).toEqual(['Rabatt 1.00: Berechnet']);
		expect(rows('49.05', '0.04')).toEqual([
			'Rabatt 1.00: Berechnet',
			'Effektiver Preis 49.00: Berechnet',
			`Rundung +0.05: ${more}`
		]);
		expect(rows('49.95')).toEqual(['Effektiver Preis 50.00: Berechnet', `Rundung -0.05: ${less}`]);
	});

	it('calls it rounding only below 1 unit, or 10 in a currency without decimals', () => {
		const last = (...args: Parameters<typeof rows>) => rows(...args).at(-1);
		expect(last('48.01', '0.04')).toBe(`Rundung -0.99: ${less}`);
		expect(last('48.00', '0.04')).toBe(`Differenz -1.00: ${less}`);
		expect(last('51.00')).toBe(`Differenz +1.00: ${more}`);
		expect(last('40', '0.04', 'JPY')).toMatch(/^Rundung -9:/);
		expect(last('39', '0.04', 'JPY')).toMatch(/^Differenz -10:/);
	});
});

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
	const month = (
		name: string,
		stop_count: number,
		fuel: string,
		cost_count = 0,
		other = '0.00'
	) => ({
		month: name,
		stop_count,
		cost_count,
		fuel_total: fuel,
		other_total: other,
		total: (Number(fuel) + Number(other)).toFixed(2)
	});
	it('says in its head how many, the total, and with both kinds what each of them is', () => {
		void setLocale('de', { reload: false });
		const head = (...args: Parameters<typeof month>) => {
			const { count, total, split } = monthHead(month(...args));
			return [count, total, split].map((text) => text?.replaceAll(',', '.'));
		};
		expect(head('2026-12', 2, '122.77')).toEqual(['2 Stopps', '122.77', undefined]);
		expect(head('2026-12', 0, '0.00', 1, '12.00')).toEqual(['1 Eintrag', '12.00', undefined]);
		expect(head('2026-12', 2, '122.77', 2, '730.00')).toEqual([
			'4 Einträge',
			'852.77',
			'Tanken 122.77 · Kosten 730.00'
		]);
	});
	it('groups by the local date, newest first, with the totals of the server', () => {
		const totals = [month('2026-12', 9, '700.00'), month('2026-10', 1, '50.00')];
		const groups = byMonth(
			[
				stop({ id: 'c' }),
				stop({ id: 'b', local_date: '2026-12-01' }),
				stop({ id: 'a', local_date: '2026-10-31' })
			],
			totals
		);
		expect(groups.map((g) => [g.month, g.entries.map((s) => s.id), g.total?.stop_count])).toEqual([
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
		expect(groups.map((g) => [g.month, g.entries.length, g.total])).toEqual([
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
		const why = (over: Partial<FuelStop>) => noConsumption(stop({ consumption: without, ...over }));
		expect(why({ missed_previous: true })?.text).toMatch(/^Vor diesem Stopp fehlt ein Tankstopp/);
		expect(why({})?.text).toMatch(/^Seit dem letzten vollen Tank fehlt ein Tankstopp/);
		const known = stop({ consumption: { state: 'known', l_per_100km: '7.00' } });
		expect(noConsumption(known)).toBeNull();
		expect(stopStatus(known).kind).toBe('value');
		expect(stopStatus(known).text).toMatch(/^7[.,]0 L\/100 km$/);
		expect(stopCount(1)).toBe('1 Stopp');
		expect(stopCount(2)).toBe('2 Stopps');
	});
});
