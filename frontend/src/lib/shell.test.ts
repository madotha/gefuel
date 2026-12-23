import { describe, expect, it } from 'vitest';
import { currentTab, hasNavigation } from './shell.ts';

describe('navigation of the app shell', () => {
	it('shows on the tabs and the pages below them', () => {
		for (const path of [
			'/',
			'/history',
			'/history/0190f5d4',
			'/stats',
			'/more',
			'/vehicles',
			'/vehicles/0190f5d4',
			'/settings',
			'/prices',
			'/about',
			'/admin'
		]) {
			expect(hasNavigation(path, true), path).toBe(true);
		}
	});

	it('hides on the form and on the pages before the app starts', () => {
		for (const path of [
			'/add',
			'/vehicles/new',
			'/login',
			'/setup',
			'/password',
			'/invite',
			'/unknown'
		]) {
			expect(hasNavigation(path, true), path).toBe(false);
		}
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
		expect(currentTab('/', '/settings')).toBeUndefined();
	});
});
