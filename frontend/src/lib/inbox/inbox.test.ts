import { describe, expect, it } from 'vitest';
import type { InboxEntry } from '#lib/api/client.ts';
import { bellText, countLeft, savedCount, saveCount, toSee } from './rules.ts';
import { entryText } from './texts.ts';

const today = '2026-12-26';
const entry = (over: Partial<InboxEntry>): InboxEntry => ({
	id: 'e1',
	kind: 'plan_due',
	version: 2,
	unread: true,
	created_at: '2026-12-20T10:00:00Z',
	updated_at: '2026-12-26T10:00:00Z',
	resolved_at: null,
	vehicle: { id: 'v1', name: 'Kombi' },
	plan: { id: 'p1', kind: 'task', category: 'inspection', title: null },
	subject: 'due',
	stage: 'early',
	due_date: '2027-01-06',
	due_km: null,
	cost: null,
	person: null,
	role: null,
	...over
});
const said = (over: Partial<InboxEntry>) => {
	const { title, line, target } = entryText(entry(over), today);
	return { title, line, target };
};

describe('the bell', () => {
	it('has a number only while something is unread', () => {
		expect([0, 1, 99, 100].map(bellText)).toEqual(['', '1', '99', '99+']);
		expect(countLeft(1, 3)).toBe(0);
	});

	it('marks what is new, in the version that was shown', () => {
		expect(toSee([entry({}), entry({ id: 'e2', unread: false })])).toEqual([
			{ id: 'e1', version: 2 }
		]);
	});

	it('remembers the last number of the same person only', () => {
		const items: Record<string, string> = {};
		const store = {
			getItem: (key: string) => items[key] ?? null,
			setItem: (key: string, value: string) => void (items[key] = value),
			removeItem: (key: string) => void delete items[key]
		};
		saveCount('kim', 3, store);
		expect([savedCount('kim', store), savedCount('alex', store)]).toEqual([3, 0]);
		saveCount(null, 0, store);
		expect(savedCount('kim', store)).toBe(0);
		expect(savedCount('kim', null)).toBe(0);
	});
});

describe('an entry in words', () => {
	it('counts the days from the day it is read', () => {
		expect(said({})).toEqual({
			title: 'Prüfung in 11 Tagen',
			line: expect.stringMatching(/^Kombi · am 6\. Jan/),
			target: { to: 'plan', vehicle: 'v1', plan: 'p1' }
		});
		// Written as "early", read on the day itself or later.
		expect(said({ due_date: today }).title).toBe('Prüfung ist heute fällig');
		expect(said({ due_date: '2026-12-20' }).title).toBe('Prüfung ist überfällig');
	});

	it('tells the members about the archive', () => {
		const about = { plan: null, person: 'Alex', due_date: null, stage: null, subject: null };
		const to = { to: 'vehicle', vehicle: 'v1' };
		expect(said({ ...about, kind: 'vehicle_archived' })).toEqual({
			title: '„Kombi“ ist jetzt im Archiv',
			line: 'archiviert von Alex',
			target: to
		});
		expect(said({ ...about, kind: 'vehicle_reactivated' })).toMatchObject({
			title: '„Kombi“ ist wieder in Gebrauch',
			target: to
		});
	});

	it('says what kilometres say', () => {
		expect(said({ due_date: null, due_km: '71700', stage: 'due' }).title).toBe(
			'Prüfung ist fällig'
		);
		expect(said({ due_date: '2027-06-01', due_km: '71700', stage: 'due' })).toMatchObject({
			title: 'Prüfung ist fällig',
			line: expect.stringMatching(/bei 71.?700 km$/)
		});
	});

	it('tells the notice deadline of a contract, and what was done meanwhile', () => {
		expect(said({ subject: 'notice', stage: 'due' }).title).toBe('Prüfung: noch 11 Tage kündbar');
		const done = entryText(entry({ resolved_at: '2026-12-25T10:00:00Z' }), today);
		expect(done).toMatchObject({ resolved: true });
		expect(done.title).toMatch(/^Prüfung: erledigt am 25\. Dez/);
	});

	it('leads where something can still be seen', () => {
		expect(
			said({
				kind: 'cost_logged',
				cost: { id: 'c1', amount: '390.00', currency: 'EUR' },
				due_date: '2026-12-01'
			})
		).toMatchObject({
			title: expect.stringMatching(/^Prüfung eingetragen: 390[.,]00 EUR$/),
			target: { to: 'cost', cost: 'c1' }
		});
		expect(said({ kind: 'access_granted', plan: null, person: 'Kim', role: 'member' })).toEqual({
			title: 'Du hast Zugriff auf „Kombi“',
			line: 'als Mitglied · freigegeben von Kim',
			target: { to: 'vehicle', vehicle: 'v1' }
		});
		expect(
			said({ kind: 'access_removed', plan: null, vehicle: { id: null, name: 'Kombi' } }).target
		).toBeNull();
		// The account is gone.
		expect(said({ kind: 'member_left', plan: null }).title).toBe(
			'jemand hat das Fahrzeug verlassen'
		);
	});
});
