/**
 * Requests of which only the newest counts, e.g. while the map moves: each one waits a moment, and a newer one ends it.
 * `ask` gives null for one that was overtaken.
 */
export class Newest {
	#now: AbortController | null = null;

	async ask<T>(work: (cancel: AbortSignal) => Promise<T>, waitMs = 0): Promise<T | null> {
		this.stop();
		const { signal } = (this.#now = new AbortController());
		if (waitMs > 0) await new Promise((done) => setTimeout(done, waitMs));
		if (signal.aborted) return null;
		try {
			const answer = await work(signal);
			return signal.aborted ? null : answer;
		} catch (caught) {
			if (signal.aborted) return null;
			throw caught;
		}
	}

	stop(): void {
		this.#now?.abort();
	}
}
