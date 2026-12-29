import { goto, refreshAll } from '$app/navigation';
import { resolve } from '$app/paths';
import { api, failureOf, redirectFor, type Me, type TileId } from '#lib/api/client.ts';
import { chosenTiles, fullStandard, tilesOf } from './board.ts';
import { Saver } from './saver.ts';

/**
 * The choice of tiles of the signed-in person while it is changed. A change counts at once and is saved at once; a quick row of changes is
 * sent one after the other (`Saver`), and what is on the screen is the last of them until the account has it.
 */
export class BoardChoice {
	/** What was chosen last and is on its way. `undefined`: nothing; `null`: the standard. */
	ahead = $state.raw<TileId[] | null | undefined>(undefined);
	/** Set when the server did not take a change: the screen shows what it has, and says so. */
	failed = $state(false);

	readonly #saver: Saver<TileId[] | null>;
	readonly #me: () => Pick<Me, 'board'>;

	constructor(me: () => Pick<Me, 'board'>) {
		this.#me = me;
		this.#saver = new Saver<TileId[] | null>({
			send: (tiles) => api.setBoard(tiles),
			failed: async (error) => {
				const target = redirectFor(failureOf(error));
				if (target) {
					await goto(resolve(target), { invalidateAll: true });
					return;
				}
				this.failed = true;
				// The change did not come about: what the account has counts again.
				this.ahead = undefined;
			},
			settled: async () => {
				try {
					await refreshAll();
				} catch {
					// Saved, but not read again: what was chosen stays on the screen.
					return;
				}
				// A change made while the account was read again stays.
				if (this.#saver.busy === 0) this.ahead = undefined;
			}
		});
	}

	/** The tiles on the overview. */
	get list(): TileId[] {
		return this.ahead === undefined ? tilesOf(this.#me()) : (this.ahead ?? [...fullStandard]);
	}

	/** Nothing was chosen: the standard counts. */
	get standard(): boolean {
		return this.ahead === undefined ? chosenTiles(this.#me()) === null : this.ahead === null;
	}

	set(tiles: TileId[]): void {
		this.failed = false;
		this.ahead = tiles;
		this.#saver.save(tiles);
	}

	reset(): void {
		this.failed = false;
		this.ahead = null;
		this.#saver.save(null);
	}
}
