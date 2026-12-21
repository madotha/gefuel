import { describe, expect, it } from 'vitest';
import { QUIET_ZONE, groupKey, qrPath, qrSize } from './qr.ts';

describe('qrPath', () => {
	it('draws one rectangle per run of dark modules, inside the quiet zone', () => {
		const q = QUIET_ZONE;
		expect(qrPath(['110', '001', '000'])).toBe(`M${q} ${q}h2v1h-2zM${q + 2} ${q + 1}h1v1h-1z`);
	});

	it('draws nothing for an empty or light code', () => {
		expect(qrPath([])).toBe('');
		expect(qrPath(['00', '00'])).toBe('');
	});

	it('sizes the drawing with the quiet zone on both sides', () => {
		expect(qrSize(new Array<string>(21).fill('0'.repeat(21)))).toBe(21 + 2 * QUIET_ZONE);
	});
});

describe('groupKey', () => {
	it('groups the key in fours', () => {
		expect(groupKey('ABCDEFGHIJ')).toBe('ABCD EFGH IJ');
		expect(groupKey('')).toBe('');
	});
});
