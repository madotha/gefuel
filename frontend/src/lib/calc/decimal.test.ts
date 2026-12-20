import { describe, expect, it } from 'vitest';
import {
	add,
	compare,
	dec,
	decimalPlaces,
	divRound,
	formatDecimal,
	mul,
	parseDecimal,
	roundHalfAway,
	sub
} from './decimal.ts';

const s = formatDecimal;

describe('decimal', () => {
	it('parses plain decimal strings only', () => {
		expect(parseDecimal('42.370')).toEqual({ units: 42370n, scale: 3 });
		expect(parseDecimal('-0.05')).toEqual({ units: -5n, scale: 2 });
		expect(parseDecimal('171')).toEqual({ units: 171n, scale: 0 });
		for (const bad of ['', '1,5', '.5', '5.', '1e3', ' 1', '+1', '1_000', 'NaN', '--1']) {
			expect(parseDecimal(bad)).toBeNull();
		}
	});

	it('formats with the scale kept', () => {
		for (const text of ['0', '1.850', '0.001', '-0.05', '5224', '123456789012345678901234.5']) {
			expect(s(dec(text))).toBe(text);
		}
		expect(s(dec('-0.00'))).toBe('0.00');
	});

	it('counts decimals without trailing zeros', () => {
		expect(decimalPlaces(dec('1.850'))).toBe(2);
		expect(decimalPlaces(dec('10.000'))).toBe(0);
		expect(decimalPlaces(dec('0.0001'))).toBe(4);
	});

	it('adds, subtracts, multiplies and compares exactly', () => {
		expect(s(add(dec('0.1'), dec('0.2')))).toBe('0.3');
		expect(s(sub(dec('78.81'), dec('2.1185')))).toBe('76.6915');
		expect(s(mul(dec('42.37'), dec('1.859')))).toBe('78.76583');
		expect(compare(dec('1.50'), dec('1.5'))).toBe(0);
		expect(compare(dec('-1'), dec('0.001'))).toBe(-1);
	});

	it('rounds half away from zero', () => {
		expect(s(roundHalfAway(dec('4.625'), 2))).toBe('4.63');
		expect(s(roundHalfAway(dec('-4.625'), 2))).toBe('-4.63');
		expect(s(roundHalfAway(dec('4.6249'), 2))).toBe('4.62');
		expect(s(roundHalfAway(dec('15'), 2))).toBe('15.00');
		expect(s(roundHalfAway(dec('1498.5'), 0))).toBe('1499');
	});

	it('divides exactly before rounding', () => {
		expect(s(divRound(dec('78.81'), dec('42.37'), 3))).toBe('1.860');
		expect(s(divRound(dec('1'), dec('8'), 2))).toBe('0.13');
		expect(s(divRound(dec('-1'), dec('8'), 2))).toBe('-0.13');
		expect(s(divRound(dec('1000.00'), dec('0.001'), 3))).toBe('1000000.000');
		expect(() => divRound(dec('1'), dec('0.0'), 2)).toThrow(RangeError);
	});
});
