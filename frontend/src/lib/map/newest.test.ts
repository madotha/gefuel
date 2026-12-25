import { expect, it } from 'vitest';
import { Newest } from './newest.ts';

it('answers only the newest question and ends the others', async () => {
	const newest = new Newest();
	const ended: string[] = [];
	const ask = (name: string, wait = 0) =>
		newest.ask(async (cancel) => {
			cancel.addEventListener('abort', () => ended.push(name));
			await new Promise((done) => setTimeout(done, 5));
			return name;
		}, wait);
	const started = ask('first');
	const waiting = ask('second', 20);
	expect(await Promise.all([started, waiting, ask('third')])).toEqual([null, null, 'third']);
	// The second never became a request.
	expect(ended).toEqual(['first']);
});

it('passes a failure on, but not that of an ended request', async () => {
	const newest = new Newest();
	await expect(newest.ask(() => Promise.reject(new Error('lost')))).rejects.toThrow('lost');
	const old = newest.ask(async (cancel) => {
		await new Promise((done) => cancel.addEventListener('abort', done));
		throw new Error('ended');
	});
	newest.stop();
	expect(await old).toBeNull();
});
