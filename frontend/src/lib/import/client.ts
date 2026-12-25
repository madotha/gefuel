import { limits, ReadError, type Table } from './table.ts';
import type { WorkerMessage } from './worker.ts';

/** Without a sign of life for so long the worker is ended. */
export const PATIENCE_MS = 20_000;

const startWorker = (): Worker =>
	new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });

/**
 * Reads a file in a worker of its own, so that a broken or hostile one costs neither the page nor the server anything.
 * Rejects with a `ReadError`. The worker is gone afterwards, however it ends.
 */
export async function readFile(file: Blob, start: () => Worker = startWorker): Promise<Table[]> {
	if (file.size > limits.fileBytes) throw new ReadError('too_big');
	let bytes: ArrayBuffer;
	try {
		bytes = await file.arrayBuffer();
	} catch {
		// Moved or changed since it was chosen.
		throw new ReadError('failed');
	}
	const worker = start();
	let timer: ReturnType<typeof setTimeout> | undefined;
	try {
		return await new Promise<Table[]>((resolve, reject) => {
			const wait = () => {
				clearTimeout(timer);
				timer = setTimeout(() => reject(new ReadError('too_slow')), PATIENCE_MS);
			};
			worker.onmessage = ({ data }: MessageEvent<WorkerMessage>) => {
				if (data.kind === 'progress') wait();
				else if (data.kind === 'tables') resolve(data.tables);
				else reject(new ReadError(data.code));
			};
			worker.onerror = () => reject(new ReadError('failed'));
			wait();
			worker.postMessage(bytes, [bytes]);
		});
	} finally {
		clearTimeout(timer);
		worker.terminate();
	}
}
