import type { ExchangeRate, FuelStop } from '#lib/api/client.ts';
import { formatDate, formatNumber } from '#lib/number.ts';
import { m } from '#lib/paraglide/messages.js';
import { currencyOf, type StopValues } from './form.ts';

/** What is known about the automatic rate for the form's currency and date. */
export type RateLookup =
	| 'idle'
	| 'asking'
	| 'failed'
	| ExchangeRate
	/** No connection: the last rate this device has seen, of whatever day. Only for a rough amount. */
	| { last: ExchangeRate };

/** The rate of the stop that is edited, as long as its currency is still in the form. */
export type KeptRate = Pick<FuelStop, 'currency' | 'fx_rate' | 'fx_source' | 'fx_rate_date'>;

type RateValues = Pick<StopValues, 'currency' | 'fx_rate' | 'fx_refresh'>;

const lastOf = (lookup: RateLookup): ExchangeRate | null =>
	typeof lookup === 'object' && 'last' in lookup ? lookup.last : null;

const answerOf = (lookup: RateLookup): ExchangeRate | null =>
	typeof lookup === 'string' || 'last' in lookup ? null : lookup;

/** The amount in the vehicle's currency is only a rough one: the server finds the rate when the stop is sent. */
export const isApproximate = (
	values: RateValues,
	kept: KeptRate | null,
	lookup: RateLookup
): boolean =>
	!typedRate(values) && !keptRate(normal(values), kept) && Boolean(lastOf(lookup)?.rate);

const typedRate = (values: RateValues) => values.fx_rate.trim() !== '';

/** The stored ECB rate, while the edit leaves it alone: it stays, also when the date changes. */
function keptRate(values: RateValues & { currency: string }, kept: KeptRate | null) {
	const stays =
		kept?.fx_source === 'ecb' && kept.currency === values.currency && !values.fx_refresh;
	return stays && !typedRate(values) ? kept : null;
}

const normal = (values: RateValues): RateValues => ({
	...values,
	currency: currencyOf(values as StopValues)
});

/** The rate the stop will be saved with, as far as it is known: typed, stored or automatic. */
export function rateInUse(
	values: RateValues,
	kept: KeptRate | null,
	lookup: RateLookup
): string | null {
	if (typedRate(values)) return values.fx_rate;
	return (
		keptRate(normal(values), kept)?.fx_rate ??
		answerOf(lookup)?.rate ??
		lastOf(lookup)?.rate ??
		null
	);
}

/** The text below the field: which rate counts and of which day, or why one has to be typed. */
export function rateHint(values: RateValues, kept: KeptRate | null, lookup: RateLookup): string {
	const stored = keptRate(normal(values), kept);
	if (stored?.fx_rate_date) {
		return m.stop_fx_kept({
			rate: formatNumber(stored.fx_rate),
			date: formatDate(stored.fx_rate_date)
		});
	}
	const answer = answerOf(lookup);
	if (answer?.rate && answer.rate_date) {
		const found = { rate: formatNumber(answer.rate), date: formatDate(answer.rate_date) };
		return typedRate(values) ? m.stop_fx_typed(found) : m.stop_fx_found(found);
	}
	if (typedRate(values)) return m.stop_fx_hint();
	if (lookup === 'asking') return m.stop_fx_asking();
	if (lookup === 'failed') return m.stop_fx_failed();
	const last = lastOf(lookup);
	if (last?.rate && last.rate_date) {
		return m.stop_fx_last({ rate: formatNumber(last.rate), date: formatDate(last.rate_date) });
	}
	switch (answer?.reason) {
		case 'not_covered':
			return m.stop_fx_not_covered();
		case 'loading':
			return m.stop_fx_loading();
		case 'unavailable':
			return m.stop_fx_unavailable();
		case 'off':
			return m.stop_fx_off();
		default:
			return m.stop_fx_hint();
	}
}

/** The day whose rate could replace the stored one: the date was changed since. */
export function newerRateDay(
	values: RateValues,
	kept: KeptRate | null,
	lookup: RateLookup
): string | null {
	const day = answerOf(lookup)?.rate_date ?? null;
	return keptRate(normal(values), kept) && day !== kept?.fx_rate_date ? day : null;
}
