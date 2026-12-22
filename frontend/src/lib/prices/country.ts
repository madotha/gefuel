import { isCountry, type Country } from './services.ts';

/** Why a country stands on top of the page. */
export type Reason = 'chosen' | 'currency' | 'language' | 'time-zone';

export interface Guess {
	country: Country;
	reason: Reason;
}

export interface Hints {
	/** The country picked on this device before. */
	chosen?: string | null;
	/** The currency of the active vehicle, if there is one. */
	currency?: string | null;
	/** The browser's languages, e.g. `navigator.languages`. */
	languages?: readonly string[];
	/** The device's time zone. */
	timeZone?: string | null;
}

/** Time zones that belong to one country. */
const zones: Record<string, Country> = {
	'Europe/Zurich': 'CH',
	'Europe/Berlin': 'DE',
	'Europe/Busingen': 'DE',
	'Europe/Vienna': 'AT',
	'Europe/Paris': 'FR',
	'Europe/Rome': 'IT',
	'Europe/Vaduz': 'LI',
	'Europe/Madrid': 'ES',
	'Atlantic/Canary': 'ES',
	'Europe/Lisbon': 'PT',
	'Atlantic/Madeira': 'PT',
	'Atlantic/Azores': 'PT',
	'Europe/London': 'GB'
};

/** The region of a language tag ("de-AT" is AT, "en-GB" is GB), if it has one that Gefuel knows. */
function regionOf(tag: string): Country | null {
	try {
		const region = new Intl.Locale(tag).region;
		return isCountry(region) ? region : null;
	} catch {
		return null;
	}
}

/**
 * The country to show first, without asking for the location and without any request: what was picked on this device;
 * else from the active vehicle's currency (CHF is Switzerland, GBP the United Kingdom); for the euro, and when there is
 * no vehicle, the region of the browser's languages, then the device's time zone. Any other currency, or nothing that
 * points to a country: null.
 */
export function guessCountry(hints: Hints): Guess | null {
	if (isCountry(hints.chosen)) return { country: hints.chosen, reason: 'chosen' };
	const currency = hints.currency?.toUpperCase() ?? null;
	if (currency === 'CHF') return { country: 'CH', reason: 'currency' };
	if (currency === 'GBP') return { country: 'GB', reason: 'currency' };
	if (currency !== null && currency !== 'EUR') return null;
	for (const tag of hints.languages ?? []) {
		const country = regionOf(tag);
		if (country !== null) return { country, reason: 'language' };
	}
	const zone = hints.timeZone ? zones[hints.timeZone] : undefined;
	return zone ? { country: zone, reason: 'time-zone' } : null;
}
