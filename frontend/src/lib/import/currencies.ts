/** Ways to write a currency besides its code. "kr" is missing on purpose: it can be three of them. */
const SIGNS = new Map([
	['€', 'EUR'],
	['euro', 'EUR'],
	['euros', 'EUR'],
	['fr', 'CHF'],
	['sfr', 'CHF'],
	['franken', 'CHF'],
	['£', 'GBP'],
	['$', 'USD'],
	['zł', 'PLN'],
	['zloty', 'PLN'],
	['kč', 'CZK'],
	['forint', 'HUF'],
	['ft', 'HUF'],
	['kuna', 'HRK']
]);

/** Codes looked for inside a longer text: the ones somebody fuels in, without those that are words in capitals (ALL, TRY). */
const IN_TEXT =
	'AED AUD BAM BGN CAD CHF CZK DKK EUR GBP GEL HRK HUF ISK JPY MAD MDL MKD NOK NZD PLN RON RSD SEK TND UAH USD ZAR'.split(
		' '
	);

/** The code for a cell that holds nothing but a currency; null when it is none. The server has the last word. */
export function currencyCode(text: string): string | null {
	const typed = text.trim();
	const sign = SIGNS.get(typed.toLowerCase().replace(/\.$/, ''));
	if (sign) return sign;
	const code = typed.toUpperCase();
	// Historic codes are not in every browser's list.
	return IN_TEXT.includes(code) || Intl.supportedValuesOf('currency').includes(code) ? code : null;
}

const WORD = `€|£|\\$|(?<![\\p{L}])(?:${IN_TEXT.join('|')}|(?:[Ee]uros?|EURO|[Ss]?[Ff]r\\.|[Ff]ranken|[Zz]loty|zł|Kč|[Ff]orint|[Kk]una))(?![\\p{L}])`;

const codeOf = (word: string): string =>
	SIGNS.get(word.toLowerCase().replace(/\.$/, '')) ?? word.toUpperCase();

/** The currencies a text names, each once. */
export const currenciesIn = (text: string): string[] => [
	...new Set([...text.matchAll(new RegExp(WORD, 'gu'))].map(([word]) => codeOf(word)))
];

export interface PriceInText {
	currency: string;
	/** With a decimal point. */
	price: string;
}

const PRICE = new RegExp(
	`(?<![\\d.,])(\\d{1,5}(?:[.,]\\d{1,4})?)\\s*(${WORD})\\s*(?:/|pro|per)\\s*(?:l|liter|litre|lt)(?![\\p{L}])`,
	'giu'
);

/** The price per litre a note names ("1,749 EUR/L"); null when there is none, or more than one. */
export function priceIn(text: string): PriceInText | null {
	const found = [...text.matchAll(PRICE)];
	if (found.length !== 1) return null;
	const [, price, word] = found[0];
	return { currency: codeOf(word), price: price.replace(',', '.') };
}

/** What a cash register rounds to: up to one such step below the calculated amount is nothing to ask about. */
export function cashStep(currency: string): string {
	switch (currency) {
		case 'DKK':
			return '0.5';
		case 'CZK':
		case 'NOK':
		case 'SEK':
			return '1';
		case 'HUF':
			return '5';
		case 'JPY':
			return '1';
	}
	return '0.05';
}
