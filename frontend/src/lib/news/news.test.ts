import { describe, expect, it } from 'vitest';
import { lists, newsFor, unseenNews, type NewsLine } from './news.ts';

const line: NewsLine = { title: () => 'x', text: () => 'y' };
/** As many lists, the first line of each named after its place from the oldest. */
const some = (count: number): NewsLine[][] =>
	Array.from({ length: count }, (_, index) => [{ ...line, title: () => `${count - index}` }]);
const me = (news_seen: string | null | undefined, news_releases?: string[], is_admin = false) => ({
	news_seen,
	news_releases,
	is_admin
});

describe('the lists of changes', () => {
	it('are short', () => {
		expect(lists.length).toBeGreaterThan(0);
		for (const lines of lists) {
			expect(lines.length).toBeGreaterThan(0);
			expect(lines.length).toBeLessThanOrEqual(5);
		}
	});

	it('leave out what only concerns admins', () => {
		const all = [[line, { ...line, admins: true as const }]];
		expect(newsFor(me(null, ['0.6.0']), all)[0].lines).toHaveLength(1);
		expect(newsFor(me(null, ['0.6.0'], true), all)[0].lines).toHaveLength(2);
		const onlyAdmins = [[{ ...line, admins: true as const }]];
		expect(unseenNews(me(null, ['0.6.0']), onlyAdmins)).toBeNull();
		expect(unseenNews(me(null, ['0.6.0'], true), onlyAdmins)?.version).toBe('0.6.0');
	});

	it('get their release from the server, side by side from the oldest one', () => {
		const pairs = (versions: string[] | undefined, count: number) =>
			newsFor(me(null, versions), some(count)).map(({ version, lines }) => [
				version,
				lines[0].title()
			]);
		expect(pairs(['0.6.0', '0.5.0'], 2)).toEqual([
			['0.6.0', '2'],
			['0.5.0', '1']
		]);
		// The app is newer than the server: its newest list waits.
		expect(pairs(['0.6.0', '0.5.0'], 3)).toEqual([
			['0.6.0', '2'],
			['0.5.0', '1']
		]);
		// The server is newer than the app, which does not have the newest list yet.
		expect(pairs(['0.7.0', '0.6.0', '0.5.0'], 2)).toEqual([
			['0.6.0', '2'],
			['0.5.0', '1']
		]);
		expect(pairs(undefined, 2)).toEqual([]);
	});
});

describe('what a person has not seen', () => {
	const versions = ['0.10.0', '0.9.0', '0.4.0'];
	const all = some(3);

	it('is the newest list only, however many releases were skipped', () => {
		expect(unseenNews(me(null, versions), all)?.version).toBe('0.10.0');
		expect(unseenNews(me('0.4.0', versions), all)?.version).toBe('0.10.0');
		// As text, 0.9.0 would be the newer one.
		expect(unseenNews(me('0.9.0', versions), all)?.version).toBe('0.10.0');
	});

	it('is nothing once it is closed, also after a release without a list', () => {
		expect(unseenNews(me('0.10.0', versions), all)).toBeNull();
		expect(unseenNews(me('0.10.2', versions), all)).toBeNull();
	});

	it('is nothing the server cannot remember', () => {
		expect(unseenNews(me(undefined, versions), all)).toBeNull();
	});
});
