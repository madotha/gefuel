/**
 * Services that show current fuel prices, per country. Gefuel only links to them: it fetches, embeds, copies and sends
 * nothing. The list is checked by hand before each release (concept/operations.md); `checked` is the day of the last
 * check, shown as a month.
 */

/** Countries by ISO 3166 code (GB is the United Kingdom), in the order the page lists them. */
export const countries = ['CH', 'DE', 'AT', 'FR', 'IT', 'LI', 'ES', 'PT', 'GB'] as const;
export type Country = (typeof countries)[number];

export const isCountry = (value: unknown): value is Country =>
	typeof value === 'string' && (countries as readonly string[]).includes(value);

/** A text in both languages. */
export interface Localized {
	de: string;
	en: string;
}

/** What kind of service: shown as a small label. */
export type Kind = 'official' | 'club' | 'community' | 'private' | 'list';

export interface Service {
	id: string;
	country: Country;
	name: Localized;
	operator: Localized;
	kind: Kind;
	url: string;
	/** Key of the short description in the message files. */
	note: string;
	/** Day of the last manual check, `YYYY-MM-DD`. */
	checked: string;
	/**
	 * `false`: the provider asks for permission before it is linked. The page shows the address as text with a button
	 * to copy it, and never as a link, not even a hidden one.
	 */
	link: boolean;
}

const checked = '2026-12-22';
const same = (text: string): Localized => ({ de: text, en: text });

export const services: readonly Service[] = [
	{
		id: 'tcs',
		country: 'CH',
		name: same('TCS Benzinpreis-Radar'),
		operator: { de: 'Touring Club Schweiz', en: 'Touring Club Switzerland' },
		kind: 'community',
		url: 'https://benzin.tcs.ch/',
		note: 'prices_note_tcs',
		checked,
		link: true
	},
	{
		id: 'adac',
		country: 'DE',
		name: same('ADAC Kraftstoffpreise'),
		operator: same('ADAC e.V.'),
		kind: 'club',
		url: 'https://www.adac.de/verkehr/tanken-kraftstoff-antrieb/kraftstoffpreise/',
		note: 'prices_note_adac',
		checked,
		link: true
	},
	{
		id: 'tankerkoenig',
		country: 'DE',
		name: same('Tankerkönig'),
		operator: { de: 'Privat betrieben', en: 'Privately run' },
		kind: 'private',
		url: 'https://www.tankerkoenig.de/',
		note: 'prices_note_tankerkoenig',
		checked,
		link: true
	},
	{
		id: 'bundeskartellamt',
		country: 'DE',
		name: { de: 'Zugelassene Preisdienste', en: 'Approved price services' },
		operator: same('Bundeskartellamt'),
		kind: 'list',
		url: 'https://www.bundeskartellamt.de/DE/Aufgaben/MarkttransparenzstelleFuerKraftstoffe/TankApps/tankapps_node.html',
		note: 'prices_note_bundeskartellamt',
		checked,
		link: true
	},
	{
		id: 'econtrol',
		country: 'AT',
		name: same('Spritpreisrechner'),
		operator: same('E-Control'),
		kind: 'official',
		url: 'https://www.spritpreisrechner.at/',
		note: 'prices_note_econtrol',
		checked,
		link: true
	},
	{
		id: 'prix-carburants',
		country: 'FR',
		name: same('prix-carburants.gouv.fr'),
		operator: { de: 'Französisches Wirtschaftsministerium', en: 'French economy ministry' },
		kind: 'official',
		url: 'https://www.prix-carburants.gouv.fr/',
		note: 'prices_note_prix_carburants',
		checked,
		// Its legal notice asks for permission before linking.
		link: false
	},
	{
		id: 'osservaprezzi',
		country: 'IT',
		name: same('Osservaprezzi carburanti'),
		operator: same('MIMIT'),
		kind: 'official',
		url: 'https://carburanti.mise.gov.it/ospzSearch/zona',
		note: 'prices_note_osservaprezzi',
		checked,
		link: true
	},
	{
		id: 'geoportal',
		country: 'ES',
		name: same('Geoportal Gasolineras'),
		operator: same('MITECO'),
		kind: 'official',
		url: 'https://geoportalgasolineras.es/geoportal-instalaciones/Inicio',
		note: 'prices_note_geoportal',
		checked,
		link: true
	},
	{
		id: 'dgeg',
		country: 'PT',
		name: same('Preços dos combustíveis'),
		operator: same('DGEG'),
		kind: 'official',
		url: 'https://precoscombustiveis.dgeg.gov.pt/',
		note: 'prices_note_dgeg',
		checked,
		link: true
	},
	{
		id: 'fuel-finder',
		country: 'GB',
		name: { de: 'Fuel Finder: Überblick', en: 'Fuel Finder overview' },
		operator: { de: 'Britische Regierung', en: 'UK government' },
		kind: 'list',
		url: 'https://www.gov.uk/government/news/fuel-finder-for-drivers-factsheet',
		note: 'prices_note_fuel_finder',
		checked,
		link: true
	}
	// Liechtenstein: no service known.
];

export const servicesOf = (country: Country): Service[] =>
	services.filter((service) => service.country === country);

/** The services of a country that may be linked. */
export const linkableOf = (country: Country): Service[] =>
	servicesOf(country).filter((service) => service.link);

/** The one service the dashboard may open directly: the country has exactly one that may be linked. */
export function directService(country: Country | null): Service | null {
	if (country === null) return null;
	const all = servicesOf(country);
	return all.length === 1 && all[0].link ? all[0] : null;
}

/** The address without "www.", for display. */
export const hostOf = (url: string): string => new URL(url).hostname.replace(/^www\./, '');
