import {
	BATCH_MAX,
	failureOf,
	type BatchResult,
	type Failure,
	type FuelStop,
	type OdometerNeighbours,
	type StopVersion
} from '#lib/api/client.ts';
import { add, compareInstants, dec, formatDecimal } from '#lib/calc/index.ts';

/** Several stops at once: what is counted, sent and added up, without the screen and the network. */

/** What a selection adds up to. */
export interface Sums {
	count: number;
	/** Exact decimal strings. */
	litres: string;
	/** In the vehicle's currency, each stop with its own rate. */
	paid: string;
	/** The other currencies among them. */
	converted: string[];
}

export function sumsOf(stops: Iterable<FuelStop>, currency: string): Sums {
	let count = 0;
	let [litres, paid] = [dec('0'), dec('0')];
	const converted = new Set<string>();
	for (const stop of stops) {
		count += 1;
		litres = add(litres, dec(stop.volume_l));
		paid = add(paid, dec(stop.paid_total_vehicle));
		if (stop.currency !== currency) converted.add(stop.currency);
	}
	return {
		count,
		litres: formatDecimal(litres),
		paid: formatDecimal(paid),
		converted: [...converted].sort()
	};
}

/** The rows from one to the other, both included, whichever stands above; the other alone when the first is gone. */
export function between(rows: readonly FuelStop[], from: string | null, to: string): FuelStop[] {
	const end = rows.findIndex((stop) => stop.id === to);
	if (end === -1) return [];
	const start = rows.findIndex((stop) => stop.id === from);
	if (start === -1) return [rows[end]];
	return rows.slice(Math.min(start, end), Math.max(start, end) + 1);
}

export const versionOf = ({ id, version }: FuelStop): StopVersion => ({ id, version });

/**
 * From the newest to the oldest. In this order a part never marks a stop that a later part deletes: a mark stands on the
 * stop after the deleted ones.
 */
export const newestFirst = (stops: Iterable<FuelStop>): FuelStop[] =>
	[...stops].sort(
		(a, b) => compareInstants(b.occurred_at, a.occurred_at) || (a.id < b.id ? 1 : -1)
	);

export type BatchAction = 'delete' | 'restore' | 'station';

/** A stop and its version after the action: for a deleted one what brings it back. */
export interface Done {
	stop: FuelStop;
	version: number;
}

export interface Refused {
	stop: FuelStop;
	code: string;
	neighbours: OdometerNeighbours | null;
}

/** What became of every stop. */
export interface Outcome {
	action: BatchAction;
	done: Done[];
	/** Skipped, as they are now. */
	changed: FuelStop[];
	/** Skipped, not there any more. */
	gone: FuelStop[];
	refused: Refused[];
	/** Sent without an answer: it may have happened. */
	unknown: FuelStop[];
	/** Nothing happened with them, because of `failure`. */
	undone: FuelStop[];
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

export const totalOf = (outcome: Outcome): number =>
	outcome.done.length +
	outcome.changed.length +
	outcome.gone.length +
	outcome.refused.length +
	outcome.unknown.length +
	outcome.undone.length;

export const allDone = (outcome: Outcome): boolean => outcome.done.length === totalOf(outcome);

/**
 * Adds the answer about one part. `unanswered`: the versions of stops whose deletion got no answer before: when they are
 * gone now, that deletion did arrive, and the undo brings them back with the version it gave them.
 */
export function addResults(
	outcome: Outcome,
	part: readonly FuelStop[],
	results: readonly BatchResult[],
	unanswered: ReadonlyMap<string, number> = new Map()
): void {
	const byId = new Map(results.map((result) => [result.id, result]));
	for (const stop of part) {
		const result = byId.get(stop.id);
		if (result === undefined) outcome.unknown.push(stop);
		else if (result.outcome === 'done')
			outcome.done.push({ stop, version: result.version ?? stop.version });
		else if (result.outcome === 'refused')
			outcome.refused.push({
				stop,
				code: result.code ?? '',
				neighbours: result.neighbours ?? null
			});
		else if (result.current) outcome.changed.push(result.current);
		else if (outcome.action === 'delete' && unanswered.get(stop.id) === stop.version)
			outcome.done.push({ stop, version: stop.version + 1 });
		else outcome.gone.push(stop);
	}
}

/** Whether the request may have been carried out although it failed: no answer, or an error page of a proxy. */
export const mayHaveArrived = (failure: Failure): boolean =>
	failure.kind === 'network' ||
	(failure.kind === 'retry' && failure.status === 503 && failure.code === '') ||
	(failure.kind === 'problem' && failure.status >= 500 && failure.code === '');

/**
 * Sends the stops in parts, one after the other, and adds the answers to `outcome`. The first failure ends it: nothing is
 * sent twice and nothing after it is tried.
 */
export async function inParts(
	stops: readonly FuelStop[],
	outcome: Outcome,
	send: (part: FuelStop[]) => Promise<BatchResult[]>,
	onpart: (sent: number) => void = () => {},
	unanswered: ReadonlyMap<string, number> = new Map(),
	size: number = BATCH_MAX
): Promise<void> {
	for (let at = 0; at < stops.length; at += size) {
		const part = stops.slice(at, at + size);
		try {
			addResults(outcome, part, await send(part), unanswered);
		} catch (caught) {
			outcome.failure = failureOf(caught);
			outcome[mayHaveArrived(outcome.failure) ? 'unknown' : 'undone'].push(...part);
			outcome.undone.push(...stops.slice(at + size));
			return;
		}
		onpart(Math.min(at + size, stops.length));
	}
}
