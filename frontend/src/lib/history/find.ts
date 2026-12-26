import { api, failureOf } from '#lib/api/client.ts';
import { fromRef, type Entry } from './entry.ts';

export interface FoundEntry {
	/** The ID of the vehicle it belongs to. */
	vehicle: string;
	entry: Entry;
}

const fromServer = (vehicle: string, ref: string): Promise<Entry> => {
	const { id, cost } = fromRef(ref);
	return cost ? api.cost(vehicle, id) : api.fuelStop(vehicle, id);
};

/**
 * The stop or cost of an address (`refOf`) on one of the vehicles, the likeliest first; null when none has it. The address does not
 * name the vehicle, and the entry may belong to another one than the active one (a link, a switch in between).
 */
export async function findEntry(
	ref: string,
	[first, ...others]: string[],
	load: (vehicle: string, ref: string) => Promise<Entry> = fromServer
): Promise<FoundEntry | null> {
	const ask = async (vehicle: string): Promise<FoundEntry | null> => {
		try {
			return { vehicle, entry: await load(vehicle, ref) };
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'not_found') return null;
			throw caught;
		}
	};
	if (first === undefined) return null;
	const found = await ask(first);
	if (found) return found;
	const answers = await Promise.allSettled(others.map(ask));
	for (const answer of answers) {
		if (answer.status === 'fulfilled' && answer.value) return answer.value;
	}
	// "Not there" only when every vehicle said so.
	const failed = answers.find((answer) => answer.status === 'rejected');
	if (failed) throw failed.reason;
	return null;
}
