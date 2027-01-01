import { readdirSync, readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import type { Me } from '#lib/api/client.ts';
import { setLocale } from '#lib/paraglide/runtime.js';
import { entries, entriesFor, firstIds, pathOf, placeOf, type Seen } from './entries.ts';
import { isApple, shortcutOf } from './keys.ts';
import { find, fold } from './match.ts';

beforeAll(() => void setLocale('de', { reload: false }));

const me = (changes: Partial<Me> = {}): Me =>
	({
		is_admin: false,
		can_invite: false,
		costs_enabled: true,
		costs_hidden: false,
		push_enabled: true,
		reminder_channels: true,
		station_finder: true,
		fuel_price_links: true,
		board: { tiles: null },
		...changes
	}) as unknown as Me;
const seen = (changes: Partial<Seen> = {}): Seen => ({
	me: me(),
	sso: true,
	installed: false,
	keyboard: true,
	...changes
});
const admin = seen({ me: me({ is_admin: true, can_invite: true }) });
const ids = (typed: string, who = admin) => find(entriesFor(who), typed).map(({ id }) => id);

describe('what is typed', () => {
	it('finds an option by its title, by other words and in both languages', () => {
		expect(ids('dunkel')).toEqual(['appearance']);
		expect(ids('Dark Mode')).toEqual(['appearance']);
		expect(ids('2FA')).toEqual(['two-factor']);
		expect(ids('backup')).toEqual(['export']);
		expect(ids('telegram', seen())).toEqual(['channels']);
		expect(ids('sessions')).toEqual(['devices']);
	});

	it('takes umlauts and accents in every spelling', () => {
		expect(fold('Übersicht é ß')).toBe('uebersicht e ss');
		for (const typed of ['geräte', 'geraete', 'GERÄ', 'gera\u0308te'])
			expect(ids(typed)).toContain('devices');
	});

	it('needs every word, at the start of a word', () => {
		expect(ids('passwort ändern')).toEqual(['password']);
		expect(ids('passwort xyz')).toEqual([]);
		expect(ids('unkel')).toEqual([]);
		expect(ids('  ·  ')).toEqual([]);
	});

	it('puts a title that starts with it first', () => {
		expect(ids('passwort')[0]).toBe('password');
		expect(ids('karte')[0]).toBe('admin-map');
		expect(ids('push')[0]).toBe('push');
	});
});

describe('who finds what', () => {
	it('shows the administration to admins only', () => {
		expect(entriesFor(seen()).filter((entry) => entry.path?.startsWith('/admin'))).toEqual([]);
		expect(ids('karte', seen())).toEqual([]);
		expect(entries.filter((entry) => entry.path?.startsWith('/admin') && !entry.admin)).toEqual([]);
	});

	it('leaves out what is switched off, or not there on this device', () => {
		const off = seen({
			me: me({
				costs_enabled: false,
				push_enabled: false,
				reminder_channels: false,
				station_finder: false,
				fuel_price_links: false
			}),
			sso: false,
			installed: true,
			keyboard: false
		});
		const left = entriesFor(off).map(({ id }) => id);
		for (const id of [
			'offer-costs',
			'reminders',
			'plans',
			'push',
			'channels',
			'stations',
			'prices'
		])
			expect(left).not.toContain(id);
		for (const id of ['single-sign-on', 'install', 'keys', 'invitations'])
			expect(left).not.toContain(id);
		// Costs hidden by the person: the switch that brings them back is still found.
		const hidden = entriesFor(seen({ me: me({ costs_hidden: true }) })).map(({ id }) => id);
		expect(hidden).toContain('offer-costs');
		expect(hidden).not.toContain('push');
	});

	it('sends whoever may invite to the right page', () => {
		const user = seen({ me: me({ can_invite: true }) });
		expect(ids('einladen', user)).toEqual(['invitations']);
		expect(ids('einladen')).not.toContain('invitations');
	});
});

describe('the list itself', () => {
	it('has each id once, and the first ones are there', () => {
		const all = entries.map(({ id }) => id);
		expect(new Set(all).size).toBe(all.length);
		expect(all).toEqual(expect.arrayContaining(firstIds));
		for (const entry of entries) expect(!entry.path).toBe(entry.action !== undefined);
	});

	it('says where each option stands', () => {
		for (const entry of entries.filter(({ anchor }) => anchor))
			for (const wide of [false, true]) expect(placeOf(entry, wide), entry.id).toBeTruthy();
	});
});

/** What the options are made of, on each page: a new one there needs an entry, or a line below that says why not. */
describe('the options of the pages', () => {
	const src = new URL('../../', import.meta.url);
	const read = (path: string) => readFileSync(new URL(path, src), 'utf8');
	const folder = (path: string) =>
		readdirSync(new URL(path, src))
			.filter((name) => name.endsWith('.svelte'))
			.map((name) => `${path}${name}`);
	const anchorsIn = (path: string) =>
		[
			...read(path).matchAll(/<(?:Group|ListGroup|Cell|InstanceSwitch)\b[^>]*?\sid="([^"{]+)"/g)
		].map(([, id]) => id);

	const own = [
		'routes/settings/+page.svelte',
		'lib/push/PushSettings.svelte',
		'lib/channels/ChannelSettings.svelte',
		'lib/plans/ReminderDefaults.svelte',
		'lib/costs/HideSwitch.svelte',
		'lib/vehicles/VehicleDefaults.svelte',
		'lib/devices/Devices.svelte',
		'lib/keys/AccessKeys.svelte',
		'lib/export/ExportSection.svelte'
	];
	const admins = [
		...folder('lib/admin/'),
		'routes/admin/features/+page.svelte',
		'lib/sharing/SharingSwitches.svelte',
		'lib/sso/PasswordLogin.svelte',
		'lib/invitations/Invitations.svelte'
	];
	const more = [
		'lib/appearance/ThemeSwitch.svelte',
		'lib/ui/LanguageSwitch.svelte',
		'lib/offline/SignOut.svelte',
		'routes/more/+page.svelte'
	];

	/** Not an option of its own. */
	const parts = new Set([
		// Groups: what is in them has entries.
		'profile',
		'vehicles',
		'form-fields',
		'security',
		'import',
		'export',
		// Lists that belong to the option above them.
		'push-devices',
		'map-countries',
		'open-invitations',
		'export-csv',
		'export-costs'
	]);

	it.each([
		['own', own, false],
		['admin', admins, true]
	] as const)('have entries (%s)', (_, files, ofAdmins) => {
		const known = new Set(
			entries.filter((entry) => (entry.admin === true) === ofAdmins).map(({ anchor }) => anchor)
		);
		const missing = files
			.flatMap(anchorsIn)
			.filter((anchor) => !known.has(anchor) && !parts.has(anchor));
		expect(missing).toEqual([]);
	});

	it('are where the entries lead', () => {
		const ids = (files: readonly string[]) =>
			new Set(
				files.flatMap((path) => [...read(path).matchAll(/\bid="([^"{]+)"/g)].map(([, id]) => id))
			);
		const places = { own: ids(own), admins: ids(admins), more: ids(more) };
		const lost = entries.filter(({ anchor, admin: ofAdmins, path }) => {
			if (anchor === undefined) return false;
			return !places[ofAdmins ? 'admins' : path === '/more' ? 'more' : 'own'].has(anchor);
		});
		expect(lost.map(({ id }) => id)).toEqual([]);
	});

	it('lead to pages that exist', () => {
		for (const entry of entries)
			for (const wide of [false, true]) {
				const path = pathOf(entry, wide);
				if (path) expect(read(`routes${path === '/' ? '' : path}/+page.svelte`)).not.toBe('');
			}
	});
});

describe('the keys', () => {
	const press = (
		key: string,
		held: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', true>>
	) => ({
		key,
		metaKey: false,
		ctrlKey: false,
		altKey: false,
		shiftKey: false,
		...held
	});

	it('are Cmd on a Mac and Ctrl elsewhere', () => {
		expect(shortcutOf(press('k', { metaKey: true }), true)).toBe('search');
		expect(shortcutOf(press('K', { ctrlKey: true }), false)).toBe('search');
		expect(shortcutOf(press('Enter', { metaKey: true }), true)).toBe('save');
		expect(shortcutOf(press('k', { ctrlKey: true }), true)).toBeNull();
		expect(shortcutOf(press('k', { metaKey: true }), false)).toBeNull();
	});

	it('are nothing alone or with another key', () => {
		expect(shortcutOf(press('k', {}), true)).toBeNull();
		expect(shortcutOf(press('Enter', {}), false)).toBeNull();
		expect(shortcutOf(press('k', { ctrlKey: true, shiftKey: true }), false)).toBeNull();
		// AltGr on Windows.
		expect(shortcutOf(press('k', { ctrlKey: true, altKey: true }), false)).toBeNull();
	});

	it('know a Mac', () => {
		expect(isApple('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)')).toBe(true);
		expect(isApple('Mozilla/5.0 (Windows NT 10.0; Win64; x64)')).toBe(false);
	});
});
