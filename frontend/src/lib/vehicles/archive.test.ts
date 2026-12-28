import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Vehicle } from '#lib/api/client.ts';
import { somePlan } from '#lib/plans/testing.ts';
import {
	archivedOn,
	archiveFieldText,
	archiveLine,
	archiveRows,
	checkArchive,
	openText,
	type ArchiveValues
} from './archive.ts';
import { lookAt, lookedAt, stopLooking } from './looking.ts';

const typed = (over: Partial<ArchiveValues> = {}): ArchiveValues => ({
	reason: 'sold',
	date: '2026-12-03',
	odometer_km: '',
	sale_price: '',
	...over
});
const sold = { reason: 'sold', date: '2026-12-03', odometer_km: '98500.0', sale_price: '4200.00' };
const vehicle = (over: Partial<Vehicle> = {}) =>
	({ role: 'owner', currency: 'CHF', archived: sold, ...over }) as Vehicle;

describe('what is typed for the archive', () => {
	it('needs only a date', () => {
		expect(checkArchive(typed()).body).toEqual({
			reason: 'sold',
			date: '2026-12-03',
			odometer_km: null,
			sale_price: null
		});
		expect(checkArchive(typed({ date: '', odometer_km: 'x', sale_price: 'y' })).errors).toEqual({
			date: 'required',
			odometer_km: 'invalid_number',
			sale_price: 'invalid_number'
		});
	});

	it('sends a price only with a sold vehicle, and what is left of it is no error', () => {
		const values = typed({ odometer_km: '98.500', sale_price: '4200,5' });
		expect(checkArchive(values).body).toMatchObject({ odometer_km: '98500', sale_price: '4200.5' });
		expect(checkArchive({ ...values, reason: 'scrapped' }).body?.sale_price).toBeNull();
		expect(checkArchive(typed({ reason: 'other', sale_price: 'y' })).errors).toBeNull();
	});

	it('has a text for every code of the server', () => {
		const other = archiveFieldText('date', 'something new');
		const codes = {
			date: ['invalid', 'out_of_range', 'before_last_stop'],
			odometer_km: ['invalid', 'too_many_decimals', 'out_of_range', 'below_last_stop'],
			sale_price: ['invalid', 'out_of_range', 'too_many_decimals', 'too_large', 'not_allowed']
		};
		for (const [field, all] of Object.entries(codes))
			for (const code of all) expect(archiveFieldText(field, code), code).not.toBe(other);
	});
});

describe('what the archive says', () => {
	it('names reason and date, in the list only the year and whose it is', () => {
		expect(archivedOn({ reason: 'sold', date: '2026-12-03' })).toMatch(
			/verkauft am 0?3\.12\.2026$/
		);
		expect(archivedOn({ reason: 'other', date: '2026-12-03' })).toMatch(/^Archiviert am/);
		expect(archiveLine(vehicle())).toBe('Verkauft 2026');
		const shared = vehicle({ role: 'member', owner_display_name: 'Alex' });
		expect(archiveLine(shared)).toBe('Verkauft 2026 · geteilt von Alex');
	});

	it('has rows only for what was typed', () => {
		expect(archiveRows(vehicle())).toHaveLength(4);
		expect(archiveRows(vehicle()).at(-1)?.value).toMatch(/^4.?200[.,]00 CHF$/);
		const bare = { reason: 'other', date: '2026-12-03', odometer_km: null, sale_price: null };
		expect(archiveRows(vehicle({ archived: bare as Vehicle['archived'] }))).toHaveLength(2);
	});

	it('names what is open, contracts first, and counts the rest', () => {
		const plan = (title: string, over = {}) => somePlan({ title, ...over });
		expect(openText([])).toBe('');
		expect(openText([plan('Alt', { ended_at: '2026-01-01T00:00:00Z' })])).toBe('');
		expect(openText([plan('Service')])).toMatch(/^Noch offen: Service\. Gefuel/);
		const five = ['A', 'B', 'C', 'D'].map((title) => plan(title));
		expect(openText([...five, plan('Haftpflicht', { kind: 'contract' })])).toMatch(
			/^Noch offen: Haftpflicht, A, B, 2 weitere\. Denk ans Kündigen/
		);
		// Not "1 more".
		expect(openText(five)).toContain('A, B, C, D.');
	});
});

describe('looking at an archived vehicle', () => {
	afterEach(() => {
		stopLooking();
		vi.unstubAllGlobals();
	});

	it('is remembered for one account, until it ends', () => {
		lookAt('mia', 'polo');
		expect(lookedAt('mia')).toBe('polo');
		expect(lookedAt('tom')).toBeNull();
		stopLooking();
		expect(lookedAt('mia')).toBeNull();
	});

	it('is there again after a reload, and copes with damaged values', () => {
		for (const [stored, found] of [
			['{"user":"mia","vehicle":"polo"}', 'polo'],
			['{', null],
			['5', null],
			['{"user":"mia"}', null]
		]) {
			vi.stubGlobal('sessionStorage', { getItem: () => stored, removeItem: () => undefined });
			expect(lookedAt('mia')).toBe(found);
		}
	});
});
