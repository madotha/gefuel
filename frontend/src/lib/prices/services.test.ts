import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { countries, directService, hostOf, linkableOf, services, servicesOf } from './services.ts';

const messages = (locale: string): Record<string, string> =>
	JSON.parse(readFileSync(new URL(`../../../messages/${locale}.json`, import.meta.url), 'utf8'));

describe('the list of price services', () => {
	it('has https addresses, each once', () => {
		for (const service of services)
			expect(new URL(service.url).protocol, service.id).toBe('https:');
		expect(new Set(services.map((service) => service.url)).size).toBe(services.length);
		expect(new Set(services.map((service) => service.id)).size).toBe(services.length);
	});

	it('names a known country and has a date of the last check', () => {
		for (const service of services) {
			expect(countries, service.id).toContain(service.country);
			expect(service.checked, service.id).toMatch(/^\d{4}-\d{2}-\d{2}$/);
			expect(Number.isNaN(Date.parse(service.checked)), service.id).toBe(false);
		}
	});

	it('has its texts in both languages', () => {
		const de = messages('de');
		const en = messages('en');
		for (const service of services) {
			for (const text of [service.name, service.operator]) {
				expect(text.de.trim(), service.id).not.toBe('');
				expect(text.en.trim(), service.id).not.toBe('');
			}
			expect(de[service.note], service.note).toBeTruthy();
			expect(en[service.note], service.note).toBeTruthy();
		}
	});

	it('links every service except the one that asks to be asked first', () => {
		expect(services.filter((service) => !service.link).map((service) => service.id)).toEqual([
			'prix-carburants'
		]);
	});

	it('knows no service for Liechtenstein, the others have one or more', () => {
		expect(servicesOf('LI')).toEqual([]);
		for (const country of countries.filter((country) => country !== 'LI'))
			expect(servicesOf(country).length, country).toBeGreaterThan(0);
		expect(linkableOf('FR')).toEqual([]);
	});

	it('opens a service directly only for exactly one that may be linked', () => {
		expect(directService('CH')?.id).toBe('tcs');
		expect(directService('AT')?.id).toBe('econtrol');
		expect(directService('DE')).toBeNull();
		expect(directService('FR')).toBeNull();
		expect(directService('LI')).toBeNull();
		expect(directService(null)).toBeNull();
	});

	it('shows the host without www', () => {
		expect(hostOf('https://www.adac.de/verkehr/')).toBe('adac.de');
		expect(hostOf('https://benzin.tcs.ch/')).toBe('benzin.tcs.ch');
	});
});
