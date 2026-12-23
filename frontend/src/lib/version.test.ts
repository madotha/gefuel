import { expect, it } from 'vitest';
import { inPreparation, isNewer } from './version.ts';

it('compares releases as numbers, never as text', () => {
	expect(isNewer('0.10.0', '0.9.9')).toBe(true);
	expect(isNewer('0.9.9', '0.10.0')).toBe(false);
	expect(isNewer('1.0.0', '0.99.99')).toBe(true);
	expect(isNewer('0.6.10', '0.6.9')).toBe(true);
	expect(isNewer('0.6.0', '0.6.0')).toBe(false);
});

it('takes a version in preparation for the release it becomes', () => {
	expect(isNewer('0.6.0', '0.6.0-dev')).toBe(false);
	expect(isNewer('0.6.0-dev', '0.6.0')).toBe(false);
	expect(isNewer('0.6.0-dev', '0.5.1')).toBe(true);
	expect(inPreparation('0.6.0-dev')).toBe(true);
	expect(inPreparation('0.6.0')).toBe(false);
});

it('finds nothing newer or older than what is no version', () => {
	for (const text of ['', 'latest', '0.6', 'v0.6.0']) {
		expect(isNewer('0.6.0', text), text).toBe(false);
		expect(isNewer(text, '0.6.0'), text).toBe(false);
	}
});
