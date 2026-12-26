import {
	BATCH_MAX,
	failureOf,
	type BatchResult,
	type Failure,
	type OdometerNeighbours,
	type StopVersion
} from '#lib/api/client.ts';
import { isCost, isStop, type Entry } from './entry.ts';
import { add, compareInstants, dec, formatDecimal } from '#lib/calc/index.ts';

/** Several stops and costs at once: what is counted, sent and added up, without the screen and the network. */

/** What a selection adds up to. */
export interface Sums {
	count: number;
	/** So many of them are costs. */
	costs: number;
	/** Exact decimal strings. */
	litres: string;
	/** In the vehicle's currency, each entry with its own rate; a cost without an amount adds nothing. */
	paid: string;
	/** The other currencies among them. */
	converted: string[];
}

export function sumsOf(entries: Iterable<Entry>, currency: string): Sums {
	let [count, costs] = [0, 0];
	let [litres, paid] = [dec('0'), dec('0')];
	const converted = new Set<string>();
	for (const entry of entries) {
		count += 1;
		if (isCost(entry)) {
			costs += 1;
			paid = add(paid, dec(entry.amount_vehicle ?? '0'));
		} else {
			litres = add(litres, dec(entry.volume_l));
			paid = add(paid, dec(entry.paid_total_vehicle));
		}
		if (entry.currency && entry.currency !== currency) converted.add(entry.currency);
	}
	return {
		count,
		costs,
		litres: formatDecimal(litres),
		paid: formatDecimal(paid),
		converted: [...converted].sort()
	};
}

/** The rows from one to the other, both included, whichever stands above; the other alone when the first is gone. */
export function between(rows: readonly Entry[], from: string | null, to: string): Entry[] {
	const end = rows.findIndex((stop) => stop.id === to);
	if (end === -1) return [];
	const start = rows.findIndex((stop) => stop.id === from);
	if (start === -1) return [rows[end]];
	return rows.slice(Math.min(start, end), Math.max(start, end) + 1);
}

export const versionOf = ({ id, version }: Entry): StopVersion => ({ id, version });

/**
 * From the newest to the oldest. In this order a part never marks a stop that a later part deletes: a mark stands on the
 * stop after the deleted ones.
 */
export const newestFirst = <T extends Entry>(entries: Iterable<T>): T[] =>
	[...entries].sort(
		(a, b) => compareInstants(b.occurred_at, a.occurred_at) || (a.id < b.id ? 1 : -1)
	);

export type BatchAction = 'delete' | 'restore' | 'station';

/** An entry and its version after the action: for a deleted one what brings it back. */
export interface Done {
	entry: Entry;
	version: number;
}

export interface Refused {
	entry: Entry;
	code: string;
	neighbours: OdometerNeighbours | null;
}

/** What became of every entry. */
export interface Outcome {
	action: BatchAction;
	done: Done[];
	/** Skipped, as they are now. */
	changed: Entry[];
	/** Skipped, not there any more. */
	gone: Entry[];
	refused: Refused[];
	/** Sent without an answer: it may have happened. */
	unknown: Entry[];
	/** Nothing happened with them, because of `failure`. */
	undone: Entry[];
	failure: Failure | null;
	/** The stops go without a mark on the stretches: right only once all of them are gone. */
	unmarked: boolean;
}

export const emptyOutcome = (action: BatchAction, done: Done[] = []): Outcome => ({
	action,
	done: [...done],
	changed: [],
	gone: [],
	refused: [],
	unknown: [],
	undone: [],
	failure: null,
	unmarked: false
});

/** Every entry the action was about. */
export const entriesIn = ({ done, changed, gone, refused, unknown, undone }: Outcome): Entry[] => [
	...done.map(({ entry }) => entry),
	...changed,
	...gone,
	...refused.map(({ entry }) => entry),
	...unknown,
	...undone
];

export const totalOf = (outcome: Outcome): number => entriesIn(outcome).length;

export const allDone = (outcome: Outcome): boolean => outcome.done.length === totalOf(outcome);

/** The server's word about one stop or cost. A single cost is never refused. */
export type EntryResult = Omit<BatchResult, 'current'> & { current?: Entry | null };

/**
 * Adds the answer about one part. `unanswered`: the versions of entries whose deletion got no answer before: when they are
 * gone now, that deletion did arrive, and the undo brings them back with the version it gave them.
 */
export function addResults(
	outcome: Outcome,
	part: readonly Entry[],
	results: readonly EntryResult[],
	unanswered: ReadonlyMap<string, number> = new Map()
): void {
	const byId = new Map(results.map((result) => [result.id, result]));
	for (const entry of part) {
		const result = byId.get(entry.id);
		if (result === undefined) outcome.unknown.push(entry);
		else if (result.outcome === 'done')
			outcome.done.push({ entry, version: result.version ?? entry.version });
		else if (result.outcome === 'refused')
			outcome.refused.push({
				entry,
				code: result.code ?? '',
				neighbours: result.neighbours ?? null
			});
		else if (result.current) outcome.changed.push(result.current);
		else if (outcome.action === 'delete' && unanswered.get(entry.id) === entry.version)
			outcome.done.push({ entry, version: entry.version + 1 });
		else outcome.gone.push(entry);
	}
}

/** Whether the request may have been carried out although it failed: no answer, or an error page of a proxy. */
export const mayHaveArrived = (failure: Failure): boolean =>
	failure.kind === 'network' ||
	(failure.kind === 'retry' && failure.status === 503 && failure.code === '') ||
	(failure.kind === 'problem' && failure.status >= 500 && failure.code === '');

/** Parts of what the server takes at once. Stops and costs are different requests: the stops go first, because only they can ask. */
export function partsOf(entries: readonly Entry[], size: number = BATCH_MAX): Entry[][] {
	const parts: Entry[][] = [];
	for (const kind of [entries.filter(isStop), entries.filter(isCost)])
		for (let at = 0; at < kind.length; at += size) parts.push(kind.slice(at, at + size));
	return parts;
}

/**
 * Sends the entries in parts, one after the other, and adds the answers to `outcome`. The first failure ends it: nothing is
 * sent twice and nothing after it is tried.
 */
export async function inParts(
	entries: readonly Entry[],
	outcome: Outcome,
	send: (part: Entry[]) => Promise<EntryResult[]>,
	onpart: (sent: number) => void = () => {},
	unanswered: ReadonlyMap<string, number> = new Map(),
	size: number = BATCH_MAX
): Promise<void> {
	const parts = partsOf(entries, size);
	let sent = 0;
	for (const [at, part] of parts.entries()) {
		try {
			addResults(outcome, part, await send(part), unanswered);
		} catch (caught) {
			outcome.failure = failureOf(caught);
			outcome[mayHaveArrived(outcome.failure) ? 'unknown' : 'undone'].push(...part);
			outcome.undone.push(...parts.slice(at + 1).flat());
			return;
		}
		sent += part.length;
		onpart(sent);
	}
}
