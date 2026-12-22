import { guessCountry, type Guess } from './country.ts';
import { isCountry, type Country } from './services.ts';

const KEY = 'gefuel.prices.country';

function store(): Storage | null {
	try {
		return localStorage;
	} catch {
		return null;
	}
}

function read(): Country | null {
	try {
		const value = store()?.getItem(KEY);
		return isCountry(value) ? value : null;
	} catch {
		return null;
	}
}

let chosen = $state<Country | null>(read());

/** The country picked on this device: on the device only, not per account, never sent anywhere. */
export const priceCountry = {
	get chosen(): Country | null {
		return chosen;
	},
	choose(country: Country): void {
		chosen = country;
		try {
			store()?.setItem(KEY, country);
		} catch {
			// Storage is full or blocked: the choice holds until the page is closed.
		}
	}
};

/** The country on top, for a vehicle with this currency (none: no vehicle). */
export function countryNow(currency: string | null | undefined): Guess | null {
	return guessCountry({
		chosen,
		currency,
		languages: typeof navigator === 'undefined' ? [] : navigator.languages,
		timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
	});
}
