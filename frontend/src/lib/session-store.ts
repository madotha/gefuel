/**
 * A value that has to survive a page load in this browser tab (the way to the identity provider and back): in
 * sessionStorage, for a short time, read once. Without storage (a private window) it is simply not there afterwards.
 */
type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

export function tabStore(): Store | null {
	try {
		return sessionStorage;
	} catch {
		return null;
	}
}

export class TabValue<T> {
	#key: string;
	#minutes: number;
	#parse: (value: unknown) => T | null;
	#store: () => Store | null;

	/** `parse`: what was stored may come from another version of the app; null when it is not usable. */
	constructor(
		key: string,
		minutes: number,
		parse: (value: unknown) => T | null,
		store: () => Store | null = tabStore
	) {
		this.#key = key;
		this.#minutes = minutes;
		this.#parse = parse;
		this.#store = store;
	}

	keep(value: T, now: number = Date.now()): void {
		try {
			const until = now + this.#minutes * 60_000;
			this.#store()?.setItem(this.#key, JSON.stringify({ until, value }));
		} catch {
			// Full or not allowed: the user starts again by hand.
		}
	}

	peek(now: number = Date.now()): T | null {
		try {
			const stored: unknown = JSON.parse(this.#store()?.getItem(this.#key) ?? 'null');
			if (typeof stored !== 'object' || stored === null) return null;
			const { until, value } = stored as { until?: unknown; value?: unknown };
			// Also too far in the future: the clock was changed.
			if (typeof until !== 'number' || now > until || until - now > this.#minutes * 60_000) {
				this.drop();
				return null;
			}
			return this.#parse(value);
		} catch {
			return null;
		}
	}

	take(now: number = Date.now()): T | null {
		const value = this.peek(now);
		this.drop();
		return value;
	}

	drop(): void {
		try {
			this.#store()?.removeItem(this.#key);
		} catch {
			// Nothing was stored then.
		}
	}
}
