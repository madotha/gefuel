import { expect, it } from 'vitest';
import { deviceKind } from './device.ts';

it('tells phones and tablets from computers', () => {
	const mac =
		'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Safari/605.1.15';
	expect(deviceKind('Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X)', 5)).toBe('ios');
	expect(deviceKind(mac, 5)).toBe('ios');
	expect(deviceKind(mac, 0)).toBe('desktop');
	expect(deviceKind('Mozilla/5.0 (Linux; Android 10; K) Chrome/140.0.0.0 Mobile', 5)).toBe(
		'android'
	);
	// A laptop with a touch screen is no tablet.
	expect(deviceKind('Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140.0.0.0', 10)).toBe(
		'desktop'
	);
});
