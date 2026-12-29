/**
 * Saves a choice at once, one request after the other, so the last state is the one that stays: a quick row of taps never loses or
 * reorders a choice. Each request carries the whole list as it was at that tap. When one fails, the ones behind it are not sent (they were
 * made on a state that did not come about); `failed` shows what the server has.
 */
export interface Saving<T> {
	send(value: T): Promise<unknown>;
	/** A request failed, or `settled` did; the next ones of this row are dropped. */
	failed(error: unknown): Promise<void> | void;
	/** Nothing is on its way any more. */
	settled(): Promise<void> | void;
}

export class Saver<T> {
	private queue: Promise<void> = Promise.resolve();
	private waiting = 0;
	private epoch = 0;

	constructor(private readonly saving: Saving<T>) {}

	/** How many requests are not through yet. */
	get busy(): number {
		return this.waiting;
	}

	save(value: T): void {
		const epoch = this.epoch;
		this.waiting += 1;
		this.queue = this.queue.then(async () => {
			try {
				if (epoch === this.epoch) await this.saving.send(value);
			} catch (error) {
				await this.fail(error);
			}
			this.waiting -= 1;
			if (this.waiting > 0) return;
			try {
				await this.saving.settled();
			} catch (error) {
				await this.fail(error);
			}
		});
	}

	/** Never throws: a queue that ended with an error would not send anything any more. */
	private async fail(error: unknown): Promise<void> {
		this.epoch += 1;
		try {
			await this.saving.failed(error);
		} catch {
			// Nothing more to tell; the next change is sent as usual.
		}
	}

	/** Resolves when everything that was saved before is through. */
	get done(): Promise<void> {
		return this.queue;
	}
}
