import 'fake-indexeddb/auto';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ConsumptionStat } from '#lib/api/client.ts';
import { clearCache, KEPT_STATS, savedStat, saveStat } from './cache.ts';
import { device } from './device.ts';

/** Only told apart here, never read. */
const answer = (mark: number) => ({ stops_open: mark }) as ConsumptionStat;
const saved = async (year: number, user = 'mia', vehicle = 'kombi') =>
	(await savedStat(user, vehicle, 'consumption', year))?.answer.stops_open;

afterEach(() => vi.useRealTimers());

describe('the answers of the statistics on the device', () => {
	it('are kept per vehicle and period, for their account only, and go with the sign-out', async () => {
		await device.setAccount('mia', {});
		await saveStat('mia', 'kombi', 'consumption', '12m', answer(1));
		await saveStat('mia', 'kombi', 'consumption', 2025, answer(2));
		expect((await savedStat('mia', 'kombi', 'consumption', '12m'))?.answer).toEqual(answer(1));
		expect(await saved(2025)).toBe(2);
		expect(await saved(2025, 'mia', 'moped')).toBeUndefined();
		expect(await saved(2025, 'tom')).toBeUndefined();
		await saveStat('tom', 'kombi', 'consumption', 2024, answer(3));
		expect(await saved(2024, 'tom')).toBeUndefined();

		await clearCache();
		expect(await saved(2025)).toBeUndefined();
		// An answer that comes after it is not stored.
		await saveStat('mia', 'kombi', 'consumption', 2025, answer(4));
		expect(await saved(2025)).toBeUndefined();
	});

	it('are the newest few, and nothing else makes room for them', async () => {
		vi.useFakeTimers({ toFake: ['Date'] });
		await device.setAccount('mia', {});
		await device.setCached('mia', 'summary:kombi', 'kept');
		const first = 2000;
		for (let index = 0; index < KEPT_STATS; index += 1) {
			vi.setSystemTime(1_000_000 + index);
			await saveStat('mia', 'kombi', 'consumption', first + index, answer(index));
		}
		// Looked at again: now the second one is the oldest.
		vi.setSystemTime(2_000_000);
		await saveStat('mia', 'kombi', 'consumption', first, answer(100));
		vi.setSystemTime(2_000_001);
		await saveStat('mia', 'kombi', 'consumption', first + KEPT_STATS, answer(200));
		expect(await saved(first)).toBe(100);
		expect(await saved(first + 1)).toBeUndefined();
		expect(await saved(first + 2)).toBe(2);
		expect(await saved(first + KEPT_STATS)).toBe(200);
		expect((await device.cached('summary:kombi', 'mia'))?.value).toBe('kept');
	});
});
