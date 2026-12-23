import { describe, expect, it } from 'vitest';
import type { ExchangeRate } from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import {
	isApproximate,
	newerRateDay,
	rateHint,
	rateInUse,
	type KeptRate,
	type RateLookup
} from './rate.ts';
import { typed } from './samples.ts';

const found: ExchangeRate = { rate: '0.9412', rate_date: '2026-12-18', reason: null };
const none = (reason: ExchangeRate['reason']): ExchangeRate => ({
	rate: null,
	rate_date: null,
	reason
});
const ecb: KeptRate = {
	currency: 'EUR',
	fx_rate: '0.938',
	fx_source: 'ecb',
	fx_rate_date: '2026-12-11'
};
const manual: KeptRate = { ...ecb, fx_rate: '0.95', fx_source: 'manual', fx_rate_date: null };
const eur = (fx_rate = '', fx_refresh = false) => typed({ currency: 'eur', fx_rate, fx_refresh });

describe('the exchange rate of the form', () => {
	it('is the typed one, else the stored one, else the automatic one', () => {
		expect(rateInUse(eur(), null, found)).toBe('0.9412');
		expect(rateInUse(eur('0,95'), null, found)).toBe('0,95');
		expect(rateInUse(eur('0,95'), ecb, found)).toBe('0,95');
		expect(rateInUse(eur(), ecb, found)).toBe('0.938');
		expect(rateInUse(eur('', true), ecb, found)).toBe('0.9412');
		// A typed rate that is emptied, and another currency than the stored one.
		expect(rateInUse(eur(), manual, found)).toBe('0.9412');
		expect(rateInUse(typed({ currency: 'USD' }), ecb, found)).toBe('0.9412');
		for (const lookup of ['idle', 'asking', 'failed', none('off')] as RateLookup[]) {
			expect(rateInUse(eur(), null, lookup)).toBeNull();
		}
	});

	it('without a connection is the last one seen, only for a rough amount', () => {
		const lookup = { last: found };
		expect(rateInUse(eur(), null, lookup)).toBe('0.9412');
		expect(isApproximate(eur(), null, lookup)).toBe(true);
		expect(rateHint(eur(), null, lookup)).toMatch(/^Keine Verbindung.*0[.,]9412/);
		// The typed and the stored one are exact.
		expect(isApproximate(eur('0,95'), null, lookup)).toBe(false);
		expect(isApproximate(eur(), ecb, lookup)).toBe(false);
		expect(isApproximate(eur(), null, found)).toBe(false);
	});

	it('says which rate counts and of which day', () => {
		expect(rateHint(eur(), null, found)).toMatch(/0[.,]9412/);
		expect(rateHint(eur(), null, found)).toContain('2026');
		expect(rateHint(eur('0,95'), null, found)).toMatch(/0[.,]9412/);
		expect(rateHint(eur('0,95'), null, found)).not.toBe(rateHint(eur(), null, found));
		expect(rateHint(eur(), ecb, found)).toMatch(/0[.,]938/);
	});

	it('says why a rate has to be typed, until one is', () => {
		const texts: [RateLookup, string][] = [
			['asking', m.stop_fx_asking()],
			['failed', m.stop_fx_failed()],
			[none('off'), m.stop_fx_off()],
			[none('not_covered'), m.stop_fx_not_covered()],
			[none('loading'), m.stop_fx_loading()],
			[none('unavailable'), m.stop_fx_unavailable()]
		];
		for (const [lookup, text] of texts) {
			expect(rateHint(eur(), null, lookup)).toBe(text);
			expect(rateHint(eur('0,95'), null, lookup)).toBe(m.stop_fx_hint());
		}
	});

	it("offers another day's rate only for a stored ECB rate", () => {
		expect(newerRateDay(eur(), ecb, found)).toBe('2026-12-18');
		expect(newerRateDay(eur(), ecb, { ...found, rate_date: '2026-12-11' })).toBeNull();
		expect(newerRateDay(eur('', true), ecb, found)).toBeNull();
		expect(newerRateDay(eur('0,95'), ecb, found)).toBeNull();
		expect(newerRateDay(eur(), manual, found)).toBeNull();
		expect(newerRateDay(eur(), null, found)).toBeNull();
		expect(newerRateDay(eur(), ecb, 'asking')).toBeNull();
	});
});
