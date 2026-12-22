import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fieldMessage, failureMessage } from '#lib/api/messages.ts';
import { m } from '#lib/paraglide/messages.js';
import { linkRows } from './link.ts';
import { initials, peopleOf } from './people.ts';
import { latestSearch } from './search.ts';

const members = [
	{ user_id: 'u2', display_name: 'Lea Schmid', role: 'member' as const },
	{ user_id: 'u3', display_name: 'Lea Schmid', role: 'read_only' as const }
];

describe('everyone with access', () => {
	it('starts with the owner and marks one’s own row by ID, not by name', () => {
		const own = peopleOf(
			{ role: 'owner', owner_display_name: 'Lea Schmid' },
			{ id: 'u1' },
			members
		);
		expect(own.map(({ role, you }) => [role, you])).toEqual([
			['owner', true],
			['member', false],
			['read_only', false]
		]);
		const shared = peopleOf(
			{ role: 'read_only', owner_display_name: 'Lea Schmid' },
			{ id: 'u3' },
			members
		);
		expect(shared.map(({ you }) => you)).toEqual([false, false, true]);
		expect(shared[0].id).toBeNull();
	});
});

describe('initials', () => {
	it.each([
		['Mia Keller', 'MK'],
		['Anna', 'A'],
		['  jonas   von  berg ', 'JB'],
		['élodie', 'É'],
		['🚗 Fan', '🚗F'],
		['', '']
	])('of "%s" are "%s"', (name, expected) => {
		expect(initials(name)).toBe(expected);
	});
});

describe('the search', () => {
	beforeEach(() => void vi.useFakeTimers());
	afterEach(() => void vi.useRealTimers());

	it('waits for a pause in typing and ignores late answers', async () => {
		const asked: string[] = [];
		const shown: string[] = [];
		const answers: Record<string, (value: string) => void> = {};
		const search = latestSearch(
			(text) => {
				asked.push(text);
				return new Promise<string>((done) => (answers[text] = done));
			},
			(answer) => shown.push(answer),
			() => shown.push('failed')
		);
		search.ask('', true);
		await vi.advanceTimersByTimeAsync(0);
		expect(asked).toEqual(['']);
		search.ask('l');
		await vi.advanceTimersByTimeAsync(100);
		search.ask('le');
		await vi.advanceTimersByTimeAsync(300);
		expect(asked).toEqual(['', 'le']);
		answers['le']('for le');
		answers['']('for nothing');
		await vi.advanceTimersByTimeAsync(0);
		expect(shown).toEqual(['for le']);
		search.ask('lea');
		search.stop();
		await vi.advanceTimersByTimeAsync(1000);
		expect(asked).toEqual(['', 'le']);
	});

	it('reports only the failure of the newest one', async () => {
		const failed: unknown[] = [];
		const search = latestSearch(
			(text) => Promise.reject(new Error(text)),
			() => undefined,
			(error) => failed.push((error as Error).message)
		);
		search.ask('a', true);
		search.ask('b', true);
		await vi.advanceTimersByTimeAsync(10);
		expect(failed).toEqual(['b']);
	});
});

describe('the QR code of a link', () => {
	it('is a square of dark and light modules with the three corner marks', () => {
		const rows = linkRows(`https://gefuel.example.org/invite#${'a'.repeat(43)}`);
		expect(rows.length).toBeGreaterThanOrEqual(29);
		expect(rows.every((row) => row.length === rows.length && /^[01]+$/.test(row))).toBe(true);
		const end = rows.length - 7;
		const corner = (x: number, y: number) => rows.slice(y, y + 7).map((row) => row.slice(x, x + 7));
		const mark = ['1111111', '1000001', '1011101', '1011101', '1011101', '1000001', '1111111'];
		for (const [x, y] of [
			[0, 0],
			[end, 0],
			[0, end]
		]) {
			expect(corner(x, y)).toEqual(mark);
		}
	});
});

describe('the refusals of the sharing API', () => {
	it('have a text of their own', () => {
		const unknown = m.error_unexpected();
		const text = (code: string, status = 409) =>
			failureMessage({ kind: 'problem', status, code, requestId: null });
		const texts = [
			'sharing_from_list_off',
			'sharing_by_link_off',
			'already_member',
			'own_vehicle',
			'owner_cannot_leave',
			'instance_invitation',
			'invitation_invalid',
			'too_many_open_invitations',
			'user_disabled',
			'forbidden',
			'not_found'
		].map((code) => text(code));
		expect(texts).not.toContain(unknown);
		expect(new Set(texts).size).toBe(texts.length);
		for (const [field, code] of [
			['user_id', 'unknown'],
			['user_id', 'not_a_member'],
			['search', 'invalid']
		]) {
			expect(fieldMessage(field, code)).not.toBe(m.field_invalid());
		}
	});
});
