import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PATIENCE_MS, readFile } from './client.ts';
import { limits } from './table.ts';
import type { WorkerMessage } from './worker.ts';

/** A worker that only says what the test tells it to. */
class FakeWorker {
	onmessage: ((event: { data: WorkerMessage }) => void) | null = null;
	onerror: (() => void) | null = null;
	postMessage = vi.fn();
	terminate = vi.fn();
	say = (data: WorkerMessage) => this.onmessage?.({ data });
}

describe('readFile', () => {
	let worker: FakeWorker;
	beforeEach(() => {
		vi.useFakeTimers();
		worker = new FakeWorker();
	});
	afterEach(() => void vi.useRealTimers());

	const file = { size: 3, arrayBuffer: async () => new ArrayBuffer(3) } as Blob;
	const settle = () => vi.advanceTimersByTimeAsync(0);
	/** Starts reading; how it ends is a value, so a refusal is never unhandled. */
	const started = async () => {
		const end = { value: undefined as unknown };
		readFile(file, () => worker as unknown as Worker).then(
			(tables) => (end.value = tables),
			(error) => (end.value = error.code)
		);
		await settle();
		expect(worker.postMessage).toHaveBeenCalledOnce();
		return end;
	};

	it('gives the tables and ends the worker', async () => {
		const end = await started();
		worker.say({ kind: 'tables', tables: [] });
		await settle();
		expect(end.value).toEqual([]);
		expect(worker.terminate).toHaveBeenCalledOnce();
	});

	it('ends a worker that shows no sign of life for 20 seconds, but not one that goes on', async () => {
		const end = await started();
		await vi.advanceTimersByTimeAsync(PATIENCE_MS - 1);
		worker.say({ kind: 'progress' });
		await vi.advanceTimersByTimeAsync(PATIENCE_MS - 1);
		expect(end.value).toBeUndefined();
		expect(worker.terminate).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(1);
		expect(end.value).toBe('too_slow');
		expect(worker.terminate).toHaveBeenCalledOnce();
	});

	it('says why a file was refused, and that a worker broke', async () => {
		const refused = await started();
		worker.say({ kind: 'error', code: 'protected' });
		await settle();
		expect(refused.value).toBe('protected');
		worker = new FakeWorker();
		const broken = await started();
		worker.onerror?.();
		await settle();
		expect(broken.value).toBe('failed');
	});

	it('does not even start one for a file that is too large', async () => {
		const large = { size: limits.fileBytes + 1 } as Blob;
		const start = vi.fn();
		await expect(readFile(large, start)).rejects.toMatchObject({ code: 'too_big' });
		expect(start).not.toHaveBeenCalled();
	});
});
