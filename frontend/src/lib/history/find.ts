import { api, failureOf, type FuelStop } from '#lib/api/client.ts';

export interface FoundStop {
	/** The ID of the vehicle it belongs to. */
	vehicle: string;
	stop: FuelStop;
}

/**
 * The stop with this ID on one of the vehicles, the likeliest first; null when none has it. A stop's address does not
 * name its vehicle, and the stop may belong to another one than the active one (a link, a switch in between).
 */
export async function findStop(
	id: string,
	[first, ...others]: string[],
	load: (vehicle: string, id: string) => Promise<FuelStop> = api.fuelStop
): Promise<FoundStop | null> {
	const ask = async (vehicle: string): Promise<FoundStop | null> => {
		try {
			return { vehicle, stop: await load(vehicle, id) };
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
