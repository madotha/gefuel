import { readTables } from './read.ts';
import { ReadError, type ReadErrorCode, type Table } from './table.ts';

/** What the worker says: that it goes on, and once how it ended. */
export type WorkerMessage =
	| { kind: 'progress' }
	| { kind: 'tables'; tables: Table[] }
	| { kind: 'error'; code: ReadErrorCode };

const say = (message: WorkerMessage) => postMessage(message);

/** Not more often than this: one message per step of a large file would be thousands. */
const EVERY_MS = 500;

addEventListener('message', ({ data }: MessageEvent<ArrayBuffer>) => {
	let last = Date.now();
	try {
		const tables = readTables(new Uint8Array(data), () => {
			if (Date.now() - last < EVERY_MS) return;
			last = Date.now();
			say({ kind: 'progress' });
		});
		say({ kind: 'tables', tables });
	} catch (cause) {
		say({ kind: 'error', code: cause instanceof ReadError ? cause.code : 'failed' });
	}
});
