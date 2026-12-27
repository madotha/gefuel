import { describe, expect, it } from 'vitest';
import {
	ability,
	deviceName,
	keyBytes,
	nextStep,
	parseStored,
	sameKey,
	type Found
} from './rules.ts';

const stored = { user: 'me', device: 'phone', endpoint: 'https://push/1' };
const found: Found = {
	stored,
	user: 'me',
	devices: [{ id: 'phone', current: true, paused: false }],
	permission: 'granted',
	endpoint: 'https://push/1'
};

describe('what happens when the app starts', () => {
	it.each<[string, Partial<Found>, string]>([
		['all is well', {}, 'nothing'],
		['never switched on', { stored: null }, 'nothing'],
		['someone else is signed in', { user: 'other', devices: null }, 'forget'],
		['the server was not reached', { devices: null }, 'nothing'],
		['ended on another device', { devices: [] }, 'forget'],
		['the permission was taken back', { permission: 'denied', endpoint: null }, 'remove'],
		['signed in again', { devices: [{ id: 'phone', current: false, paused: false }] }, 'renew'],
		['the browser has another address', { endpoint: 'https://push/2' }, 'renew'],
		['the browser has lost its subscription', { endpoint: null }, 'renew'],
		['paused', { devices: [{ id: 'phone', current: false, paused: true }] }, 'nothing']
	])('%s', (_, change, step) => {
		expect(nextStep({ ...found, ...change })).toBe(step);
	});
});

it('reads only what it has written', () => {
	expect(parseStored(JSON.stringify(stored))).toEqual(stored);
	for (const text of [
		null,
		'',
		'{',
		'[]',
		'{"user":"me"}',
		'{"user":1,"device":"a","endpoint":"b"}'
	])
		expect(parseStored(text)).toBeNull();
});

it('compares the key of a subscription with the server’s', () => {
	const key = keyBytes('BP_-');
	expect([...key]).toEqual([4, 255, 254]);
	expect(sameKey(key.buffer, key)).toBe(true);
	expect(sameKey(keyBytes('BP__').buffer, key)).toBe(false);
	expect(sameKey(null, key)).toBe(false);
});

it('says what stands in the way', () => {
	const facts = { supported: true, ios: false, standalone: false, permission: 'default' as const };
	expect(ability(facts)).toBe('yes');
	expect(ability({ ...facts, permission: 'denied' })).toBe('denied');
	expect(ability({ ...facts, supported: false, permission: null })).toBe('no');
	expect(ability({ ...facts, ios: true, supported: false, permission: null })).toBe('install');
	expect(ability({ ...facts, ios: true, standalone: true })).toBe('yes');
});

it('names a device', () => {
	const webkit = 'AppleWebKit/605.1.15 (KHTML, like Gecko)';
	const chrome = 'AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0';
	expect(
		deviceName(`Mozilla/5.0 (iPhone; CPU iPhone OS 18_4 like Mac OS X) ${webkit} Mobile/15E148`)
	).toBe('iPhone');
	expect(
		deviceName(
			`Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ${webkit} Version/18.4 Safari/605.1.15`
		)
	).toBe('Safari, Mac');
	expect(deviceName(`Mozilla/5.0 (Linux; Android 10; K) ${chrome} Mobile Safari/537.36`)).toBe(
		'Chrome, Android'
	);
	expect(
		deviceName(`Mozilla/5.0 (Windows NT 10.0; Win64; x64) ${chrome} Safari/537.36 Edg/140.0.0.0`)
	).toBe('Edge, Windows');
	expect(deviceName(null)).toBeNull();
});
