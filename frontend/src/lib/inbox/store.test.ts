import { afterEach, expect, it, vi } from 'vitest';
import { api, type InboxEntry } from '#lib/api/client.ts';
import { inbox } from './inbox.svelte.ts';

const entry = { id: 'e1', version: 3, unread: true } as InboxEntry;
const settle = () => new Promise((done) => setTimeout(done));

afterEach(() => {
	inbox.start(null);
	vi.restoreAllMocks();
});

it('the page opened by its address shows its entries, although it is there before the account is told', async () => {
	const asked = vi.spyOn(api, 'inbox').mockResolvedValue({ entries: [entry], unread: 1 });
	const seen = vi.spyOn(api, 'inboxSeen').mockResolvedValue({ unread: 0 });
	const leave = inbox.show();
	inbox.start('kim');
	await settle();
	expect(inbox.entries).toHaveLength(1);
	// A tap on a push message opens it like this, too: one request, not one for nobody and one more.
	expect(asked).toHaveBeenCalledOnce();
	expect([inbox.unread, inbox.isFresh('e1')]).toEqual([1, true]);

	leave();
	expect(seen).toHaveBeenCalledWith([{ id: 'e1', version: 3 }]);
	// At once, not only with the answer.
	expect(inbox.unread).toBe(0);
	await settle();
	expect(inbox.unread).toBe(0);
});

it('what could not be marked counts again', async () => {
	vi.spyOn(api, 'inbox').mockResolvedValue({ entries: [entry], unread: 1 });
	vi.spyOn(api, 'inboxSeen').mockRejectedValue(new Error('offline'));
	vi.spyOn(api, 'inboxCount').mockResolvedValue({ unread: 1 });
	inbox.start('kim');
	const leave = inbox.show();
	await settle();
	leave();
	await settle();
	expect(inbox.unread).toBe(1);
});
