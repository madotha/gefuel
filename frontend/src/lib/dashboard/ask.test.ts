import { describe, expect, it, vi } from 'vitest';
import { ApiError, type VehicleSummary } from '#lib/api/client.ts';
import { askSummary } from './ask.ts';

const answer = { currency: 'CHF' } as VehicleSummary;
const refused = new ApiError({ kind: 'validation', errors: [{ field: 'today', code: 'invalid' }] });

describe('askSummary', () => {
	it('asks with the tiles', async () => {
		const ask = vi.fn().mockResolvedValue(answer);
		expect(await askSummary(ask, ['price', 'consumption'])).toBe(answer);
		expect(ask).toHaveBeenCalledOnce();
		expect(ask).toHaveBeenCalledWith(['price', 'consumption']);
	});

	it('asks nothing extra without tiles, or with none chosen', async () => {
		for (const tiles of [null, []] as const) {
			const ask = vi.fn().mockResolvedValue(answer);
			await askSummary(ask, tiles);
			expect(ask).toHaveBeenCalledWith();
		}
	});

	it('asks once more without them when an older server refuses the parameter', async () => {
		const ask = vi.fn().mockRejectedValueOnce(refused).mockResolvedValue(answer);
		expect(await askSummary(ask, ['price'])).toBe(answer);
		expect(ask).toHaveBeenCalledTimes(2);
		expect(ask).toHaveBeenNthCalledWith(1, ['price']);
		expect(ask).toHaveBeenNthCalledWith(2);
	});

	it('does not try again when the second answer fails, too, and it is the second failure that counts', async () => {
		const ask = vi.fn().mockRejectedValue(refused);
		await expect(askSummary(ask, ['price'])).rejects.toBe(refused);
		expect(ask).toHaveBeenCalledTimes(2);
	});

	it('passes on every other failure at once', async () => {
		for (const failure of [
			new ApiError({ kind: 'network' }),
			new ApiError({ kind: 'problem', status: 404, code: 'not_found', requestId: null }),
			new ApiError({ kind: 'validation', errors: [{ field: 'tiles', code: 'unknown' }] })
		]) {
			const ask = vi.fn().mockRejectedValue(failure);
			await expect(askSummary(ask, ['price'])).rejects.toBe(failure);
			expect(ask).toHaveBeenCalledOnce();
		}
	});
});
