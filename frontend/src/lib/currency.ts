const NONE = 'BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX VND VUV XAF XOF XPF'.split(' ');
const THREE = 'BHD IQD JOD KWD LYD OMR TND'.split(' ');

/**
 * The decimals of a currency (ISO 4217), for the preview and for what may be typed. Not from Intl: browsers know other
 * numbers for some currencies. currency.test.ts compares this with the server's table. 2 for a code that is not known
 * (yet): the server decides whether it exists.
 */
export function currencyDecimals(code: string): number {
	if (NONE.includes(code)) return 0;
	return THREE.includes(code) ? 3 : 2;
}
