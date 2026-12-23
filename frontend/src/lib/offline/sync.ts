import { failureOf, type CreateFuelStop, type Failure, type FuelStop } from '#lib/api/client.ts';
import { compareInstants } from '#lib/calc/index.ts';
import type { Lock } from './lock.ts';
import type { OfflineStore, OutboxEntry } from './store.ts';

/**
 * Sends the outbox (concept/architecture.md, section 8, "Offline queue for fuel stops"). Every attempt sends the stored
 * request as it is, with the stop's ID, so the server recognises a repeat. An entry leaves the outbox only after the
 * server's answer with that stop; every other answer keeps it.
 */

/** What an answer that is not the stop means for sending. */
export type Verdict =
	/** No answer, or one that is not from Gefuel (a proxy's page): later, and nothing else now either. */
	| 'lost'
	/** The server failed at this stop: later; the stops of other vehicles go on. */
	| 'failed'
	/** Nobody is signed in: later, after signing in. */
	| 'signed-out'
	/** The server refuses it as it is: the user decides. */
	| 'refused';

export function verdictOf(failure: Failure): Verdict {
	switch (failure.kind) {
		case 'network':
		case 'retry':
			return 'lost';
		case 'unauthorized':
		case 'password_change_required':
			return 'signed-out';
		case 'validation':
			return 'refused';
		case 'problem':
			// Gefuel always says a code.
			if (failure.code === '') return 'lost';
			return failure.status >= 500 ? 'failed' : 'refused';
	}
}

/** Whether a refusal proves that the stop is not stored: those about access are given before the server looks. */
const provesAbsent = (failure: Failure): boolean =>
	failure.kind === 'validation' ||
	(failure.kind === 'problem' && failure.code === 'odometer_out_of_order');

/** Why waiting stops are not being sent. */
export type Pause = 'lost' | 'signed-out' | 'other-account' | 'store';

export type Outcome =
	| { kind: 'confirmed'; stop: FuelStop }
	/** It is still in the outbox, marked. */
	| { kind: 'refused'; entry: OutboxEntry }
	/** It is still in the outbox and is sent later. */
	| { kind: 'waiting'; pause: Pause | null }
	/** Not in the outbox any more: another tab has sent it. */
	| { kind: 'gone' };

export interface SyncDeps {
	store: Pick<OfflineStore, 'list' | 'get' | 'mark' | 'confirm'>;
	lock: Lock;
	/** The ID of the account that is signed in now. */
	whoami: () => Promise<string>;
	send: (vehicle: string, body: CreateFuelStop) => Promise<FuelStop>;
	/** The outbox changed. */
	changed: () => void;
	/** At the end of every run: what happened to stops nobody waits for, and why the rest is not sent. */
	finished: (report: Report) => void;
	/** For the tests. */
	timer?: { set: (run: () => void, ms: number) => unknown; clear: (timer: never) => void };
	now?: () => number;
}

export interface Report {
	confirmed: FuelStop[];
	refused: OutboxEntry[];
	pause: Pause | null;
}

/** The growing pauses between attempts without an answer. */
export const PAUSES_MS = [5_000, 15_000, 30_000, 60_000, 120_000, 300_000];
/** Another tab may be waiting for its answer: two time limits and a little more. */
const TURN_MS = 40_000;

/** In the order of time; the same instant by ID, which is in the order of entry. */
export const inOrder = (a: OutboxEntry, b: OutboxEntry): number =>
	compareInstants(a.body.occurred_at, b.body.occurred_at) || (a.id < b.id ? -1 : 1);

export class Sync {
	#deps: SyncDeps;
	#user: string | null = null;
	#running: Promise<void> | null = null;
	#again = false;
	#waiters = new Map<string, ((outcome: Outcome) => void)[]>();
	#timer: unknown = null;
	#lost = 0;
	/** The server asked to wait until then. */
	#notBefore = 0;

	constructor(deps: SyncDeps) {
		this.#deps = deps;
	}

	/** Whose stops are sent; null: nobody's. A run for someone else ends before its next stop. */
	setUser(user: string | null): void {
		if (user === this.#user) return;
		this.#user = user;
		this.#lost = this.#notBefore = 0;
		this.#clearTimer();
	}

	/** Sends what waits. `asked`: the user tapped, so a pause does not count. */
	run(asked = false): Promise<void> {
		if (!asked && this.#now() < this.#notBefore) {
			this.#schedule(this.#notBefore - this.#now());
			return this.#running ?? Promise.resolve();
		}
		if (this.#running) {
			this.#again = true;
			return this.#running;
		}
		this.#clearTimer();
		this.#running = this.#runs();
		return this.#running;
	}

	/** Sends what waits and says what became of this stop, as soon as that is known. */
	deliver(id: string): Promise<Outcome> {
		const outcome = new Promise<Outcome>((resolve) => {
			this.#waiters.set(id, [...(this.#waiters.get(id) ?? []), resolve]);
		});
		void this.run(true);
		return outcome;
	}

	async #runs(): Promise<void> {
		const report: Report = { confirmed: [], refused: [], pause: null };
		do {
			this.#again = false;
			report.pause = await this.#pass(report);
		} while (this.#again);
		// From here on a new call starts a new run: this one looks at nothing any more.
		this.#running = null;
		if (report.pause === 'lost') {
			const pause = PAUSES_MS[Math.min(this.#lost, PAUSES_MS.length - 1)];
			this.#lost += 1;
			this.#schedule(Math.max(pause, this.#notBefore - this.#now()));
		} else {
			this.#lost = 0;
		}
		for (const id of [...this.#waiters.keys()]) {
			this.#tell(id, { kind: 'waiting', pause: report.pause });
		}
		this.#deps.finished(report);
	}

	/** Once through the outbox, the oldest stop first; why it ended early or left something. */
	async #pass(report: Report): Promise<Pause | null> {
		const user = this.#user;
		if (user === null) return null;
		const tried = new Set<string>();
		const held = new Set<string>();
		let left: Pause | null = null;
		for (;;) {
			let entries: OutboxEntry[];
			try {
				entries = await this.#deps.store.list(user);
			} catch {
				return 'store';
			}
			if (this.#user !== user) return null;
			const waiting = entries
				.filter((entry) => entry.state === 'waiting' && !tried.has(entry.id))
				.filter((entry) => !held.has(entry.vehicle))
				.sort(inOrder);
			// Someone stands in front of the form: that vehicle first.
			const urgent = entries.filter(({ id }) => this.#waiters.has(id)).map((e) => e.vehicle);
			const next = waiting.find((entry) => urgent.includes(entry.vehicle)) ?? waiting[0];
			for (const id of this.#waiters.keys()) {
				// Not there, not to be sent: another tab was quicker.
				const entry = entries.find((other) => other.id === id);
				if (!entry) this.#tell(id, { kind: 'gone' });
				else if (entry.state === 'refused') this.#tell(id, { kind: 'refused', entry });
			}
			if (!next) return left;
			tried.add(next.id);
			const turn = await this.#deps.lock
				.run(() => this.#attempt(user, next.id), TURN_MS)
				.catch(() => null);
			// The other tab is still at it, or the store fails: later.
			if (turn === null) return 'store';
			if (!turn.ran) return 'lost';
			this.#deps.changed();
			const { value: result } = turn;
			switch (result.kind) {
				case 'confirmed':
					this.#lost = 0;
					if (!this.#tell(next.id, result)) report.confirmed.push(result.stop);
					break;
				case 'refused':
					if (!this.#tell(next.id, result)) report.refused.push(result.entry);
					break;
				case 'gone':
					this.#tell(next.id, result);
					break;
				case 'failed':
					// The later stops of this vehicle wait for this one.
					held.add(next.vehicle);
					left = 'lost';
					break;
				case 'stopped':
					return result.pause;
			}
		}
	}

	/** One stop, alone on this device. Everything is read again: another tab may have been here before. */
	async #attempt(
		user: string,
		id: string
	): Promise<
		| Extract<Outcome, { kind: 'confirmed' | 'refused' | 'gone' }>
		| { kind: 'failed' }
		| { kind: 'stopped'; pause: Pause }
	> {
		const { store, whoami, send } = this.#deps;
		const entry = await store.get(user, id);
		if (entry === null) return { kind: 'gone' };
		if (entry.state === 'refused') return { kind: 'refused', entry };
		try {
			// The browser sends whatever session it has: someone else may have signed in, in another tab.
			if ((await whoami()) !== user) return { kind: 'stopped', pause: 'other-account' };
		} catch (caught) {
			const failure = failureOf(caught);
			this.#respect(failure);
			const signedOut = verdictOf(failure) === 'signed-out';
			return { kind: 'stopped', pause: signedOut ? 'signed-out' : 'lost' };
		}
		// Before sending: if the app is closed now, the stop may have arrived.
		await store.mark(entry, { unanswered: true }).catch(() => null);
		let failure: Failure;
		try {
			const stop = await send(entry.vehicle, entry.body);
			if (stop?.id === entry.id) {
				// If this fails the stop stays, is sent again, and the server says again that it has it.
				await store.confirm(entry, stop).catch(() => undefined);
				return { kind: 'confirmed', stop };
			}
			// Some page between here and the server said "fine".
			failure = { kind: 'network' };
		} catch (caught) {
			failure = failureOf(caught);
		}
		switch (verdictOf(failure)) {
			case 'lost':
				this.#respect(failure);
				return { kind: 'stopped', pause: 'lost' };
			case 'signed-out':
				await store.mark(entry, { unanswered: entry.unanswered }).catch(() => null);
				return { kind: 'stopped', pause: 'signed-out' };
			case 'failed':
				return { kind: 'failed' };
			case 'refused': {
				const unanswered = provesAbsent(failure) ? false : entry.unanswered;
				const refused = { state: 'refused', failure, unanswered } as const;
				const marked = await store.mark(entry, refused);
				if (marked) return { kind: 'refused', entry: marked };
				// Corrected or sent by another tab in the meantime: the answer was about the old contents.
				return (await store.get(user, id)) === null ? { kind: 'gone' } : { kind: 'failed' };
			}
		}
	}

	#tell(id: string, outcome: Outcome): boolean {
		const waiters = this.#waiters.get(id);
		if (!waiters) return false;
		this.#waiters.delete(id);
		for (const resolve of waiters) resolve(outcome);
		return true;
	}

	#respect(failure: Failure): void {
		if (failure.kind !== 'retry' || failure.seconds === null) return;
		this.#notBefore = this.#now() + failure.seconds * 1000;
	}

	#now(): number {
		return (this.#deps.now ?? Date.now)();
	}

	#schedule(ms: number): void {
		this.#clearTimer();
		const set = this.#deps.timer?.set ?? ((run: () => void, wait: number) => setTimeout(run, wait));
		this.#timer = set(() => {
			this.#timer = null;
			void this.run();
		}, ms);
	}

	#clearTimer(): void {
		if (this.#timer === null) return;
		(this.#deps.timer?.clear ?? clearTimeout)(this.#timer as never);
		this.#timer = null;
	}
}
