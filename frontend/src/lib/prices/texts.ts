import { m } from '#lib/paraglide/messages.js';
import { getLocale } from '#lib/paraglide/runtime.js';
import { servicesOf, type Country, type Kind, type Localized, type Service } from './services.ts';

const locale = (): keyof Localized => (getLocale() === 'en' ? 'en' : 'de');

export const countryName = (country: Country): string =>
	new Intl.DisplayNames([getLocale()], { type: 'region' }).of(country) ?? country;

export const serviceName = (service: Service): string => service.name[locale()];
export const operatorName = (service: Service): string => service.operator[locale()];

/** The short description of a service, from the message files. */
export const noteOf = (service: Service): string =>
	(m as unknown as Record<string, () => string>)[service.note]();

export function kindName(kind: Kind): string {
	switch (kind) {
		case 'official':
			return m.prices_kind_official();
		case 'club':
			return m.prices_kind_club();
		case 'community':
			return m.prices_kind_community();
		case 'private':
			return m.prices_kind_private();
		case 'list':
			return m.prices_kind_list();
	}
}

/** "checked Dec. 2026": the month of the last check. */
export const checkedText = (service: Service): string =>
	m.prices_checked({
		month: new Date(`${service.checked}T12:00:00Z`).toLocaleDateString(getLocale(), {
			month: 'short',
			year: 'numeric',
			timeZone: 'UTC'
		})
	});

export const countText = (count: number): string =>
	count === 1 ? m.prices_count_one() : m.prices_count_many({ count: String(count) });

/** What a country list shows below the name: its services, or that there is none yet. */
export function servicesLine(country: Country): string {
	const all = servicesOf(country);
	return all.length === 0 ? m.prices_none() : all.map(serviceName).join(', ');
}
