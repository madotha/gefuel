import { expect, it } from 'vitest';
import { uuidv7 } from './uuid.ts';

it('a UUIDv7 starts with the time, and no two are the same', () => {
	const at = Date.UTC(2026, 2, 8, 13, 30);
	const id = uuidv7(at);
	expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
	expect(parseInt(id.replace('-', '').slice(0, 12), 16)).toBe(at);
	expect(uuidv7(at)).not.toBe(id);
});
