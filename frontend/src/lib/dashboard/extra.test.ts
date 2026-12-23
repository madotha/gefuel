import { describe, expect, it } from 'vitest';
import { extraOf, type Situation } from './extra.ts';

const now = new Date('2026-12-23T12:00:00Z');
/** Everything speaks for the card, and nothing for what comes before it. */
const card: Situation = {
	signedIn: true,
	onDashboard: true,
	offline: false,
	busy: false,
	stopNeedsAttention: false,
	news: false,
	newsClosedNow: false,
	handheld: true,
	installed: false,
	hintClosed: false,
	accountSince: '2026-12-01T12:00:00Z',
	hasStop: true,
	now
};
const news = { ...card, news: true };
const stop = { ...news, stopNeedsAttention: true };

describe('what the dashboard shows besides its content', () => {
	it('is one thing at a time: the stop, then the news, then the card', () => {
		expect(extraOf(stop)).toBe('stop');
		expect(extraOf(news)).toBe('news');
		expect(extraOf(card)).toBe('install');
	});

	it.each<[string, Partial<Situation>]>([
		['before the sign-in', { signedIn: false }],
		['over a form or another page', { onDashboard: false }]
	])('is nothing %s', (_, change) => {
		for (const at of [stop, news, card]) expect(extraOf({ ...at, ...change })).toBeNull();
	});

	it.each<[string, Partial<Situation>]>([
		['without a connection', { offline: true }],
		['while something else is open', { busy: true }]
	])('is neither the news nor the card %s', (_, change) => {
		for (const at of [news, card]) expect(extraOf({ ...at, ...change })).toBeNull();
		expect(extraOf({ ...stop, ...change })).toBe('stop');
	});

	it('shows the news on every device, also to new people without a stop', () => {
		const computer = { ...news, handheld: false, hasStop: false, hintClosed: true };
		expect(extraOf(computer)).toBe('news');
		expect(extraOf({ ...news, installed: true })).toBe('news');
	});

	it.each<[string, Partial<Situation>]>([
		['in the visit in which the news were closed', { newsClosedNow: true }],
		['on a computer', { handheld: false }],
		['in the installed app', { installed: true }],
		['after "Not now"', { hintClosed: true }],
		['before the first stop', { hasStop: false }],
		['on the first day', { accountSince: '2026-12-22T12:00:00Z' }],
		['when the age of the account is not known', { accountSince: null }],
		['when the age cannot be read', { accountSince: 'yesterday' }]
	])('does not suggest the app %s', (_, change) => {
		expect(extraOf({ ...card, ...change })).toBeNull();
	});

	it('suggests the app from the second day', () => {
		expect(extraOf({ ...card, accountSince: '2026-12-22T11:59:59Z' })).toBe('install');
	});
});
