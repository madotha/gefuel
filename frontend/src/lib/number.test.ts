import { describe, expect, it } from 'vitest';
import {
	amountText,
	decimalText,
	editableNumber,
	fitsDecimals,
	formatDate,
	formatDecimals,
	formatFixed,
	formatNumber,
	regionLocale
} from './number.ts';

describe('decimalText', () => {
	it.each([
		['55', '55'],
		['55,5', '55.5'],
		['55.50', '55.50'],
		[' 0,5 ', '0.5'],
		['12.345', '12345'],
		['12,345', '12345'],
		['12’345', '12345'],
		["12'345,6", '12345.6'],
		['12 345.6', '12345.6'],
		['1.234.567', '1234567'],
		['1.234,5', '1234.5'],
		['1,234.5', '1234.5'],
		// Not thousands, so three decimals: the server says there are too many.
		['0,123', '0.123']
	])('%s is %s', (typed, expected) => {
		expect(decimalText(typed)).toBe(expected);
	});

	it.each(['', 'abc', '-5', '1e3', ',5', '5,', '1,2,3', '12.34,5', '1.2.3', '1,2.3.4'])(
		'%s is no number',
		(typed) => {
			expect(decimalText(typed)).toBeNull();
		}
	);

	it('reads back what an input is filled with', () => {
		for (const locale of ['de-CH', 'de-DE', 'en-GB']) {
			for (const value of ['55.5', '0.25', '1000', '9999999.9']) {
				expect(decimalText(editableNumber(value, locale)), `${value} ${locale}`).toBe(value);
			}
		}
	});
});

describe('formatFixed', () => {
	it('keeps the decimals of the string, or rounds to the wanted ones', () => {
		expect(formatFixed('71.20', undefined, 'de-CH')).toBe('71.20');
		expect(formatFixed('1234.50', undefined, 'de-DE')).toBe('1.234,50');
		expect(formatFixed('5224', undefined, 'en-GB')).toBe('5,224');
		expect(formatFixed('7.00', 1, 'de-DE')).toBe('7,0');
		expect(formatFixed('6.85', 1, 'en-GB')).toBe('6.9');
	});
});

describe('for the screen', () => {
	it('takes the region of the browser', () => {
		expect(regionLocale('de', ['en-US', 'de-CH', 'de'])).toBe('de-CH');
		expect(regionLocale('de', ['fr-CH'])).toBe('de');
		expect(formatNumber('12345.6', 'de-DE')).toBe('12.345,6');
		// The apostrophe differs between ICU versions.
		expect(formatNumber('12345.6', 'de-CH')).toMatch(/^12['’]345\.6$/);
	});

	it('shows a date as it is, in every time zone', () => {
		expect(formatDate('2024-02-29', 'de-DE')).toBe('29.02.2024');
	});
});

describe('amountText', () => {
	it('takes a single separator as the decimal one, whatever follows', () => {
		expect(amountText('1.859')).toBe('1.859');
		expect(amountText('42,200')).toBe('42.200');
		expect(amountText(',5')).toBe('0.5');
		expect(amountText('42,')).toBe('42');
		expect(amountText("1'234.50")).toBe('1234.50');
		expect(amountText('1.234,50')).toBe('1234.50');
		for (const none of ['', '.', '-5', '4 l', '1,2,3']) expect(amountText(none), none).toBeNull();
	});
});

describe('formatDecimals', () => {
	it('keeps the decimals of money', () => {
		expect(formatDecimals('78.4', 2, 'de-CH')).toBe('78.40');
		expect(formatDecimals('1.859', 3, 'de-DE')).toBe('1,859');
	});
});

describe('fitsDecimals', () => {
	it('refuses a decimal too many, but not a group of thousands where one is likely', () => {
		for (const text of ['12', '12.', '12.50']) expect(fitsDecimals(text, 2), text).toBe(true);
		expect(fitsDecimals('1.200', 2)).toBe(false);
		for (const text of ['1.200', '1.200,50', '1.200.000', "1'200.50", '12,345'])
			expect(fitsDecimals(text, 2, true), text).toBe(true);
		for (const text of ['0.125', '1200.505', '1.200,505', '1.2000'])
			expect(fitsDecimals(text, 2, true), text).toBe(false);
	});
});
