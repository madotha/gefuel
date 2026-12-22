import { describe, expect, it } from 'vitest';
import { accessChanges, ownChange } from './access.ts';

const car = { id: 'a', name: 'Kombi', role: 'member' as const };
const van = { id: 'b', name: 'Van', role: 'owner' as const };

describe('changes of the access while the app is open', () => {
	it('tells about a vehicle that is gone and about another role, nothing else', () => {
		expect(accessChanges([car, van], [van, car])).toEqual([]);
		expect(accessChanges([], [car])).toEqual([]);
		expect(accessChanges([car, van], [van]).map(({ id }) => id)).toEqual(['a']);
		const texts = (['read_only', 'owner'] as const).map(
			(role) => accessChanges([car], [{ ...car, role }])[0].text
		);
		expect(new Set([...texts, accessChanges([car], [])[0].text]).size).toBe(3);
		expect(accessChanges([car], [{ ...car, name: 'Other' }])).toEqual([]);
	});

	it('knows what the user did themselves, once, and not when it was refused', async () => {
		await ownChange.during('a', async () => undefined);
		expect(ownChange.take('a')).toBe(true);
		expect(ownChange.take('a')).toBe(false);
		await expect(
			ownChange.during('a', () => Promise.reject(new Error('refused')))
		).rejects.toThrow();
		expect(ownChange.take('a')).toBe(false);
	});
});
