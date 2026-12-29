import { failureOf, type TileId, type VehicleSummary } from '#lib/api/client.ts';

/**
 * Asks for the summary with the tiles the person has on the overview. Servers up to 0.16.0 refuse the parameter (422, `today`): then it
 * is asked once more without it, and the older fields of the answer carry the five tiles of that time. Any other failure is the caller's.
 */
export async function askSummary(
	ask: (tiles?: readonly TileId[]) => Promise<VehicleSummary>,
	tiles: readonly TileId[] | null
): Promise<VehicleSummary> {
	if (tiles === null || tiles.length === 0) return ask();
	try {
		return await ask(tiles);
	} catch (caught) {
		const failure = failureOf(caught);
		if (failure.kind === 'validation' && failure.errors.some(({ field }) => field === 'today'))
			return ask();
		throw caught;
	}
}
