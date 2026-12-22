import { describe, expect, it } from 'vitest';
import { guessCountry } from './country.ts';

describe('the country on top of the price page', () => {
	it('takes the choice made on this device first', () => {
		expect(guessCountry({ chosen: 'FR', currency: 'CHF', languages: ['de-CH'] })).toEqual({
			country: 'FR',
			reason: 'chosen'
		});
	});

	it('ignores a stored value that is not a country', () => {
		expect(guessCountry({ chosen: 'XX', currency: 'CHF' })?.country).toBe('CH');
	});

	it('goes by the currency of the vehicle for CHF and GBP', () => {
		expect(guessCountry({ currency: 'CHF', languages: ['de-DE'] })).toEqual({
			country: 'CH',
			reason: 'currency'
		});
		expect(guessCountry({ currency: 'gbp' })).toEqual({ country: 'GB', reason: 'currency' });
	});

	it('goes by the region of the browser language for the euro', () => {
		expect(guessCountry({ currency: 'EUR', languages: ['en-US', 'de-AT', 'de'] })).toEqual({
			country: 'AT',
			reason: 'language'
		});
		expect(guessCountry({ currency: 'EUR', languages: ['fr-FR'] })?.country).toBe('FR');
	});

	it('then by the time zone', () => {
		expect(
			guessCountry({ currency: 'EUR', languages: ['de', 'en'], timeZone: 'Europe/Rome' })
		).toEqual({ country: 'IT', reason: 'time-zone' });
	});

	it('shows none when nothing points to a country', () => {
		expect(
			guessCountry({ currency: 'EUR', languages: ['en-US'], timeZone: 'America/Denver' })
		).toBe(null);
		expect(guessCountry({})).toBeNull();
		expect(guessCountry({ languages: ['not a tag'], timeZone: 'Europe/Brussels' })).toBeNull();
	});

	it('shows none for another currency, whatever the language says', () => {
		expect(guessCountry({ currency: 'SEK', languages: ['de-AT'], timeZone: 'Europe/Vienna' })).toBe(
			null
		);
	});

	it('also reads language and time zone without a vehicle', () => {
		expect(guessCountry({ currency: null, languages: ['de-CH'] })?.country).toBe('CH');
		expect(guessCountry({ timeZone: 'Europe/Vaduz' })?.country).toBe('LI');
	});
});
