import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { currencyDecimals } from './currency.ts';

describe('currencyDecimals', () => {
	it('agrees with the server for every currency', () => {
		const source = readFileSync(
			new URL('../../../backend/crates/gefuel/src/currency.rs', import.meta.url),
			'utf8'
		);
		const table = [...source.matchAll(/\("([A-Z]{3})", (\d)\)/g)];
		expect(table.length).toBeGreaterThan(100);
		for (const [, code, decimals] of table) {
			expect(currencyDecimals(code), code).toBe(Number(decimals));
		}
	});
});
