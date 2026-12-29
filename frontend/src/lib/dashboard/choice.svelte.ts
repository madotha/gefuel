import { onDestroy } from 'svelte';
import { goto, refreshAll } from '$app/navigation';
import { resolve } from '$app/paths';
import { api, failureOf, redirectFor, type TileId } from '#lib/api/client.ts';
import { chosenTiles, fullStandard, type BoardHolder } from './board.ts';
import { m } from '#lib/paraglide/messages.js';
import { toast } from '#lib/toast.svelte.ts';
import { Saver } from './saver.ts';

/** A list on its way to the server: that of a vehicle, or the one for all of them (`vehicle: null`). */
interface Change {
	vehicle: string | null;
	tiles: TileId[] | null;
}

/**
 * The choice of tiles of the signed-in person while it is changed: the vehicle's own list when it has one, else the one for all vehicles.
 * A change counts at once and is saved at once; a quick row of changes is sent one after the other (`Saver`), and what is on the screen is
 * the last of them until the account has it. For another vehicle it takes another instance ({#key}).
 * Make it while a component initialises: what fails after that is gone is told by a message of the app.
 */
export class BoardChoice {
	/** What was chosen last and is on its way, for all vehicles and for this one. `undefined`: nothing; `null`: no choice any more. */
	#commonAhead = $state.raw<TileId[] | null | undefined>(undefined);
	#ownAhead = $state.raw<TileId[] | null | undefined>(undefined);
	/** Why the server did not take a change, in words: the screen shows what it has. Empty: it did. */
	failed = $state('');

	readonly #saver: Saver<Change>;
	readonly #me: () => BoardHolder;
	readonly #vehicle: () => (BoardHolder & { id: string }) | null;

	constructor(me: () => BoardHolder, vehicle: () => (BoardHolder & { id: string }) | null) {
		this.#me = me;
		this.#vehicle = vehicle;
		let gone = false;
		onDestroy(() => (gone = true));
		this.#saver = new Saver<Change>({
			send: ({ vehicle, tiles }) =>
				vehicle === null ? api.setBoard(tiles) : api.setVehicleBoard(vehicle, tiles),
			failed: async (error) => {
				const target = redirectFor(failureOf(error));
				if (target) {
					await goto(resolve(target), { invalidateAll: true });
					return;
				}
				// The app only sends lists that are right: a server that refuses one is older and does not know a tile of it.
				const unknown = failureOf(error).kind === 'validation';
				this.failed = unknown ? m.board_unknown_tile() : m.board_failed();
				// Another page or vehicle is shown by now, where nothing else says it.
				if (gone) toast.show({ text: unknown ? this.failed : m.board_failed_late() });
				// The change did not come about: what the account has counts again.
				this.#settle();
			},
			settled: async () => {
				try {
					await refreshAll();
				} catch {
					// Saved, but not read again: what was chosen stays on the screen.
					return;
				}
				// A change made while the account was read again stays.
				if (this.#saver.busy === 0) this.#settle();
			}
		});
	}

	#settle(): void {
		this.#commonAhead = undefined;
		this.#ownAhead = undefined;
	}

	/** The list for all vehicles; `null`: the standard. */
	get #common(): TileId[] | null {
		return this.#commonAhead === undefined ? chosenTiles(this.#me()) : this.#commonAhead;
	}

	/** The list of this vehicle only; `null`: it has none. */
	get own(): TileId[] | null {
		return this.#ownAhead === undefined ? chosenTiles(this.#vehicle()) : this.#ownAhead;
	}

	/** The tiles on the overview. */
	get list(): TileId[] {
		return this.own ?? this.#common ?? [...fullStandard];
	}

	/** Nothing was chosen: the standard counts. */
	get standard(): boolean {
		return this.own === null && this.#common === null;
	}

	/** Changes the list that counts for this vehicle. */
	set(tiles: TileId[]): void {
		if (this.own === null) this.#save(null, tiles);
		else this.setOwn(tiles);
	}

	/** Gives this vehicle a list of its own; `null`: takes it away, and the list for all vehicles counts again. */
	setOwn(tiles: TileId[] | null): void {
		const vehicle = this.#vehicle();
		if (vehicle !== null) this.#save(vehicle.id, tiles);
	}

	/** The tiles of the standard. A list of its own stays one. */
	reset(): void {
		if (this.own === null) this.#save(null, null);
		else this.setOwn([...fullStandard]);
	}

	#save(vehicle: string | null, tiles: TileId[] | null): void {
		this.failed = '';
		if (vehicle === null) this.#commonAhead = tiles;
		else this.#ownAhead = tiles;
		this.#saver.save({ vehicle, tiles });
	}
}
