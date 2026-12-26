import type { FoundOnMap, Station } from '#lib/api/client.ts';
import { nameKey } from '#lib/stops/stations.ts';
import { Newest } from './newest.ts';
import { merge, type Spot } from './spots.ts';

export const TYPING_MS = 250;

/** The search for places and stations by name, among the map's and the vehicle's own. */
export class StationSearch {
	text = $state('');
	found = $state.raw<FoundOnMap | null>(null);
	#ask: (text: string, cancel: AbortSignal) => Promise<FoundOnMap>;
	#requests = new Newest();

	constructor(ask: (text: string, cancel: AbortSignal) => Promise<FoundOnMap>) {
		this.#ask = ask;
	}

	get searching(): boolean {
		return this.text.trim() !== '';
	}

	/** Looks for what is typed. True: there is a new answer. Throws like the API. */
	async run(wait: number): Promise<boolean> {
		if (!this.searching) {
			this.#requests.stop();
			this.found = null;
			return false;
		}
		const wanted = this.text.trim();
		const answer = await this.#requests.ask((cancel) => this.#ask(wanted, cancel), wait);
		if (answer) this.found = answer;
		return answer !== null;
	}

	clear(): void {
		this.text = '';
		void this.run(0);
	}

	stop(): void {
		this.#requests.stop();
	}

	/** The stations that were found, the vehicle's own by its names; null: nothing was searched. */
	spots(own: readonly Station[]): Spot[] | null {
		if (!this.found) return null;
		const wanted = nameKey(this.text);
		return merge(
			own.filter(({ name }) => nameKey(name).includes(wanted)),
			this.found.stations
		);
	}
}
