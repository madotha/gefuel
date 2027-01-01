import { describe, expect, it } from 'vitest';
import { homepageEntry } from './homepage.ts';

const labels = {
	days: 'Tage',
	litres: 'Getankt',
	paid: 'Bezahlt',
	consumption: 'Verbrauch',
	due: 'Fällig'
};

describe('the entry for Homepage', () => {
	it('asks for the widget of this instance, seldom, and never holds a key', () => {
		const text = homepageEntry('https://gefuel.example.org', labels, 'CHF', false);
		expect(text).toContain('url: "https://gefuel.example.org/api/v1/widget"');
		expect(text).toContain('refreshInterval: 900000');
		expect(text).toContain('Authorization: "Bearer {{HOMEPAGE_VAR_GEFUEL_KEY}}"');
		expect(text).not.toContain('gfl_');
		expect(text).toContain('label: "Bezahlt (CHF)"');
		// What is not known yet would read "null l".
		expect(text).not.toContain('suffix');
		expect(text.match(/- field: \w+/g)).toEqual([
			'- field: days_since_last_stop',
			'- field: last_litres',
			'- field: last_paid',
			'- field: consumption_l_per_100km'
		]);
	});

	it('names what is due next only with a key that tells it', () => {
		const text = homepageEntry('https://gefuel.example.org', labels, 'CHF', true);
		expect(text).toContain('- field: next_due_title\n          label: "Fällig"');
		expect(text).not.toContain('consumption');
	});
});
