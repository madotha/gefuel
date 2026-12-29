import { describe, expect, it } from 'vitest';
import { currentTab, hasNavigation, isSection, wayBy, wayTo } from './shell.ts';

describe('navigation of the app shell', () => {
	it('shows on the tabs and the pages below them', () => {
		for (const path of [
			'/',
			// About to be the dashboard, with the form over it.
			'/add',
			'/history',
			'/history/0190f5d4',
			'/history/cost-0190f5d4',
			'/costs',
			'/costs/plans',
			'/costs/contracts',
			'/costs/parts',
			'/inbox',
			'/stats/all',
			'/stats/consumption',
			'/stats/fuel-costs',
			'/stats/price',
			'/stats/stops',
			'/more',
			'/vehicles',
			'/vehicles/0190f5d4',
			'/settings',
			'/settings/import',
			'/settings/export',
			'/settings/fields',
			'/settings/board',
			'/prices',
			'/stations',
			'/about',
			'/install',
			'/admin',
			'/admin/users',
			'/admin/map'
		]) {
			expect(hasNavigation(path, true), path).toBe(true);
		}
	});

	it('hides on the form and on the pages before the app starts', () => {
		for (const path of [
			'/vehicles/new',
			'/login',
			'/setup',
			'/password',
			'/invite',
			'/unknown',
			// It only leads to the page "Costs"; no statistic has the name of another.
			'/stats',
			'/stats/unknown',
			'/admin/unknown'
		]) {
			expect(hasNavigation(path, true), path).toBe(false);
		}
	});

	it('stands beside the forms on the desktop, not beside the pages before the app starts', () => {
		expect(hasNavigation('/vehicles/new', true, true)).toBe(true);
		expect(hasNavigation('/vehicles/new', false, true)).toBe(false);
		for (const path of ['/login', '/setup', '/password', '/invite', '/unknown']) {
			expect(hasNavigation(path, true, true), path).toBe(false);
		}
	});

	it('knows the sections of "More"', () => {
		for (const path of [
			'/more',
			'/vehicles',
			'/prices',
			'/settings',
			'/settings/import',
			'/settings/export',
			'/settings/fields',
			'/settings/board',
			'/install',
			'/about',
			'/admin',
			'/admin/users'
		])
			expect(isSection(path), path).toBe(true);
		// The stations need the whole width for the map.
		for (const path of [
			'/',
			'/stations',
			'/admin/unknown',
			'/vehicles/new',
			'/vehicles/0190f5d4',
			'/add'
		])
			expect(isSection(path), path).toBe(false);
	});

	it('never shows without an account', () => {
		expect(hasNavigation('/', false)).toBe(false);
		expect(hasNavigation('/settings', false)).toBe(false);
	});

	it('marks the tab a page belongs to', () => {
		expect(currentTab('/', '/')).toBe('page');
		expect(currentTab('/more', '/more')).toBe('page');
		expect(currentTab('/more', '/settings')).toBe('true');
		expect(currentTab('/more', '/vehicles/0190f5d4')).toBe('true');
		expect(currentTab('/history', '/history/0190f5d4')).toBe('true');
		expect(currentTab('/costs', '/costs/plans')).toBe('true');
		expect(currentTab('/', '/inbox')).toBe('true');
		expect(currentTab('/', '/settings')).toBeUndefined();
	});
});

describe('which page is deeper', () => {
	it.each([
		['/', '/history', 'across', 'across'],
		['/', '/history/1', 'in', 'across'],
		['/history', '/history/1', 'in', null],
		['/history/1', '/history/2', 'across', null],
		['/history/1', '/history', 'out', null],
		// The tab of another area is not the way back.
		['/history/1', '/costs', 'across', 'across'],
		['/add', '/', 'across', 'across'],
		['/costs', '/costs/plans', 'in', 'in'],
		['/costs/plans', '/costs', 'out', 'out'],
		['/costs/plans', '/history/1', 'across', 'across'],
		['/', '/inbox', 'in', 'in'],
		['/more', '/inbox', 'in', 'in'],
		['/more', '/settings', 'in', 'across'],
		['/settings', '/settings/fields', 'in', 'across'],
		['/settings/fields', '/settings', 'out', 'across'],
		['/settings/board', '/settings', 'out', 'across'],
		['/settings/fields', '/more', 'out', 'across'],
		['/more', '/admin', 'in', 'across'],
		['/admin', '/more', 'out', 'across'],
		['/admin', '/admin/map', 'in', 'across'],
		['/admin/map', '/admin', 'out', 'across'],
		['/admin/map', '/more', 'out', 'across'],
		['/vehicles', '/vehicles/1', 'in', 'in'],
		['/vehicles/new', '/vehicles/1', 'across', 'across'],
		['/vehicles/1', '/vehicles', 'out', 'out'],
		['/vehicles/1', '/settings', 'across', 'across'],
		['/login', '/', 'across', 'across'],
		['/settings', '/login', 'across', 'across'],
		['/costs', '/costs', null, null]
	])('%s to %s', (from, to, phone, wide) => {
		expect([wayTo(from, to, false), wayTo(from, to, true)]).toEqual([phone, wide]);
	});
	it('a step back turns the way around that led there', () => {
		expect(wayBy(-1, '/history/1', '/', false)).toBe('out');
		expect(wayBy(1, '/', '/history/1', false)).toBe('in');
		expect(wayBy(-1, '/settings', '/costs', false)).toBe('out');
		expect(wayBy(-1, '/costs', '/history/1', false)).toBe('across');
		expect(wayBy(-1, '/history/1', '/history', true)).toBeNull();
	});
});
