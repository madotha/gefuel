/**
 * What a row of a sheet can hold, per kind of entry. Reading, structure and doubts do not know the kinds: another one
 * (the other costs of a vehicle) is another catalogue here, and its own way from the columns to a request.
 */
export type EntryKind = 'fuel_stop';

export type FieldType =
	'date' | 'time' | 'distance' | 'number' | 'currency' | 'boolean' | 'fuel' | 'text';

interface Field {
	type: FieldType;
	/** How such columns are called, in German and English; see `nameKey`. */
	names: readonly string[];
}

const field = (type: FieldType, names: string): Field => ({ type, names: names.split('|') });

const fuelStopFields = {
	date: field(
		'date',
		'datum|date|tag|day|tankdatum|zeitpunkt|datum uhrzeit|date time|datetime|getankt am'
	),
	time: field('time', 'uhrzeit|zeit|time'),
	odometer: field(
		'distance',
		'kilometerstand|km stand|kmstand|tachostand|tacho|zahlerstand|kilometerzahler|odometer|odo|mileage|gesamtkilometer|total km|km total|total kilometer|stand|km|kilometer'
	),
	trip_a: field(
		'distance',
		'trip a|trip|tageskilometer|tageszahler|gefahrene km|gefahrene kilometer|km gefahren|gefahren|strecke|distanz|distance'
	),
	trip_b: field('distance', 'trip b'),
	volume: field(
		'number',
		'liter|liters|litres|litre|l|menge|tankmenge|getankt|getankte liter|volumen|volume|quantity'
	),
	price_per_l: field(
		'number',
		'literpreis|preis pro liter|preis liter|preis l|price per litre|price per liter|price l|spritpreis|benzinpreis|dieselpreis|unit price|einzelpreis|preis|price'
	),
	/** At the pump, before the discount. */
	pump_total: field(
		'number',
		'preis an der saule|betrag an der saule|saulenpreis|total an der saule|total vor rabatt|betrag vor rabatt|pump total|total before discount|brutto|gross|zwischentotal|subtotal'
	),
	/** After the discount, before the till rounds. */
	effective: field(
		'number',
		'effektiver preis|effektiver betrag|effektiv|effective price|effective'
	),
	/** After the discount, as paid. */
	paid: field(
		'number',
		'bezahlt|bezahlter preis|bezahlter betrag|paid|amount paid|total paid|total|betrag|gesamtpreis|gesamtbetrag|endpreis|endbetrag|summe|kosten|tankkosten|amount|cost|total cost|total price'
	),
	coupon_per_l: field(
		'number',
		'rabatt pro liter|rabatt l|discount per litre|discount per liter|discount l|rabatt|discount|coupon|gutschein|bon|nachlass|vergunstigung'
	),
	/** The discount of the whole stop as an amount. */
	coupon_total: field(
		'number',
		'rabatt total|rabatt betrag|total rabatt|discount total|total discount'
	),
	currency: field('currency', 'wahrung|currency'),
	fx_rate: field('number', 'wechselkurs|umrechnungskurs|kurs|exchange rate|fx rate'),
	full_tank: field(
		'boolean',
		'voll|vollgetankt|voll getankt|tank voll|volltankung|vollbetankung|full tank|full|filled up'
	),
	/** The opposite question of `full_tank`. */
	partial_fill: field(
		'boolean',
		'teilbetankung|teilfullung|teiltankung|teilweise|nicht voll|partial|partial fill|partial fill up|not full'
	),
	missed_previous: field(
		'boolean',
		'tankstopp fehlt|vorher fehlt|davor fehlt|fehlende betankung|missed|missed fill up|missed previous|missed previous stop'
	),
	station: field(
		'text',
		'tankstelle|station|ort|anbieter|marke|gas station|petrol station|filling station|location|place|brand'
	),
	fuel: field(
		'fuel',
		'treibstoff|kraftstoff|treibstoffart|kraftstoffart|sorte|spritsorte|fuel type|fuel'
	),
	tags: field('text', 'tags|stichworte|schlagworte'),
	note: field(
		'text',
		'notiz|notizen|bemerkung|bemerkungen|kommentar|kommentare|anmerkung|anmerkungen|hinweis|info|note|notes|comment|comments|remark|remarks'
	)
} satisfies Record<string, Field>;

export type FieldKey = keyof typeof fuelStopFields;
export type Need = 'date' | 'volume' | 'price' | 'odometer';

export interface Catalogue {
	fields: Record<FieldKey, Field>;
	/** What a row needs, and the columns that can give it. */
	needs: Record<Need, readonly FieldKey[]>;
	/** Columns Gefuel calculates itself. */
	calculated: readonly string[];
}

export const catalogues: Record<EntryKind, Catalogue> = {
	fuel_stop: {
		fields: fuelStopFields,
		needs: {
			date: ['date'],
			volume: ['volume'],
			price: ['price_per_l', 'pump_total', 'effective', 'paid'],
			odometer: ['odometer']
		},
		calculated:
			'verbrauch|durchschnittsverbrauch|durchschnitt|consumption|average|rundung|rundungsdifferenz|rounding|differenz|difference|gespart|ersparnis|einsparung|saved|savings|kosten pro km|kosten km|preis pro km|cost per km|cost km|reichweite|range|preis nach rabatt'.split(
				'|'
			)
	}
};

export const fieldKeys = Object.keys(fuelStopFields) as FieldKey[];

/** A header without case, accents, brackets, currencies and signs; "ä" and "ae" are the same. */
export function nameKey(header: string): string {
	const plain = (text: string) =>
		text
			.toLowerCase()
			.normalize('NFD')
			.replace(/\p{M}/gu, '')
			.replaceAll('ß', 'ss')
			.replace(/([aou])e/g, '$1')
			.replace(/\b(?:chf|eur|usd|gbp|fr)\b|[^a-z0-9]+/g, ' ')
			.trim()
			.replace(/ +/g, ' ');
	return plain(header.replace(/[([{][^)\]}]*[)\]}]/g, ' ')) || plain(header);
}

function distance(a: string, b: string): number {
	let row = Array.from({ length: b.length + 1 }, (_, i) => i);
	for (let i = 1; i <= a.length; i += 1) {
		const next = [i];
		for (let j = 1; j <= b.length; j += 1) {
			next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
		}
		row = next;
	}
	return row[b.length];
}

/** How well a header fits a name: 1 is the same, below 0.6 is nothing. */
function likeness(header: string, name: string): number {
	if (header === name) return 1;
	if (name.length > 2 && ` ${header} `.includes(` ${name} `)) {
		return 0.65 + 0.25 * (name.length / header.length);
	}
	const wrong = name.length >= 9 ? 2 : name.length >= 5 ? 1 : 0;
	const near = Math.abs(header.length - name.length) <= wrong && distance(header, name) <= wrong;
	return near ? 0.75 : 0;
}

export type Use = FieldKey | 'calculated';
/** From this on a name alone is enough. */
export const SURE = 0.85;

/** What the header of a column says it is, best first. */
export function namedUses(header: string, kind: EntryKind): { use: Use; score: number }[] {
	const { fields, calculated } = catalogues[kind];
	const key = nameKey(header);
	if (key === '') return [];
	const raw = header.toLowerCase();
	// The unit says more than the word: "Rabatt CHF/L", "L/100 km".
	if (/100\s*km|km\s*\/\s*l|(?:\/|pro|per|je)\s*(?:km|kilometer)\b/.test(raw)) {
		return [{ use: 'calculated', score: 1 }];
	}
	const best = (names: readonly string[]) =>
		Math.max(...names.map((name) => likeness(key, nameKey(name))));
	const found: { use: Use; score: number }[] = [
		{ use: 'calculated', score: best(calculated) },
		...fieldKeys.map((use) => ({ use, score: best(fields[use].names) }))
	];
	if (/(?:\/|pro|per|je)\s*(?:l|lt|ltr|liter|litre)\b/.test(raw)) {
		const after = /effektiv|bezahlt|nach\b|netto|paid|effective|after|net\b/.test(raw);
		const discount = /rabatt|discount|coupon|gutschein|bon\b|nachlass|vergünstigung/.test(raw);
		const use = after ? 'calculated' : discount ? 'coupon_per_l' : 'price_per_l';
		return [{ use, score: 1 }];
	}
	return found.filter(({ score }) => score >= 0.6).sort((a, b) => b.score - a.score);
}

/** Miles, gallons and miles per gallon are refused: a silent conversion would be a silent change. */
export const isImperial = (header: string): boolean =>
	/\b(?:miles?|meilen|mpg|gallons?|gallonen)\b|[([/]\s*(?:mi|gal)\s*[)\]]/i.test(header);
