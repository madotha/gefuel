import { api } from '#lib/api/client.ts';
import { device } from './device.ts';
import { deviceLock } from './lock.ts';
import type { NewEntry, OutboxEntry } from './store.ts';
import { Sync, type Outcome, type Pause, type Report } from './sync.ts';

/** The form waits this long for the answer; then the stop is said to be on this device, and sending goes on. */
export const FORM_WAIT_MS = 10_000;

/**
 * The outbox as the screens see it: the waiting stops of the signed-in account, and when they are sent. iOS has no
 * background sync, so the app does it itself: at its start, when the browser is online again, when the app comes back to
 * the foreground, after growing pauses while it is open, and on a tap.
 */
class Outbox {
	/** The stops of the signed-in account that wait, in no order. */
	entries = $state.raw<OutboxEntry[]>([]);
	/** The entries are read (or cannot be); before that nobody may conclude that there are none. */
	ready = $state(false);
	/** On a tap: something is being sent. */
	sending = $state(false);
	/** Why the last run left something. */
	pause = $state<Pause | null>(null);

	#user: string | null = null;
	#sync: Sync | null = null;
	#channel: BroadcastChannel | null = null;
	#report: ((report: Report) => void) | null = null;

	/** Sends and shows this account's stops from now on. Returns what ends it. */
	start(user: string, report: (report: Report) => void): () => void {
		this.#user = user;
		this.#report = report;
		this.#engine().setUser(user);
		this.entries = [];
		this.ready = false;
		void this.refresh().then(() => this.run());

		const wake = () => {
			if (document.visibilityState !== 'visible') return;
			void this.refresh();
			void this.run();
		};
		addEventListener('online', wake);
		document.addEventListener('visibilitychange', wake);
		// Other tabs change the same outbox.
		if (typeof BroadcastChannel !== 'undefined') {
			this.#channel = new BroadcastChannel('gefuel-outbox');
			this.#channel.onmessage = () => void this.refresh();
		}
		return () => {
			removeEventListener('online', wake);
			document.removeEventListener('visibilitychange', wake);
			this.#channel?.close();
			this.#channel = null;
			this.#user = null;
			this.#report = null;
			this.#engine().setUser(null);
			this.entries = [];
			this.ready = false;
			this.pause = null;
		};
	}

	#engine(): Sync {
		this.#sync ??= new Sync({
			store: device,
			lock: deviceLock(device),
			whoami: async () => (await api.me()).id,
			send: api.createFuelStop,
			changed: () => this.#changed(),
			finished: (report) => {
				this.pause = report.pause;
				void this.refresh().then(() => this.#report?.(report));
			}
		});
		return this.#sync;
	}

	#changed(): void {
		this.#channel?.postMessage(null);
		void this.refresh();
	}

	async refresh(): Promise<void> {
		const user = this.#user;
		if (user === null) return;
		const entries = await device.list(user).catch(() => null);
		if (user !== this.#user) return;
		if (entries) this.entries = entries;
		this.ready = true;
	}

	/** Sends what waits, unless the server has asked for a pause. */
	run(): Promise<void> {
		return this.#engine().run();
	}

	/** The button. */
	async sendNow(): Promise<void> {
		this.sending = true;
		await this.#engine()
			.run(true)
			.finally(() => (this.sending = false));
	}

	find(id: string): OutboxEntry | null {
		return this.entries.find((entry) => entry.id === id) ?? null;
	}

	/**
	 * Stores a stop and sends it. Throws when this device cannot store it: then nothing was sent, and nothing may be
	 * called saved. `stored` is called as soon as it is safe on the device.
	 */
	async save(
		entry: NewEntry,
		stored?: (entry: OutboxEntry) => void,
		instead?: string
	): Promise<Outcome> {
		const safe = await device.put(entry, instead);
		stored?.(safe);
		this.#changed();
		void askToKeep();
		const sent = this.#engine().deliver(entry.id);
		return new Promise((done) => {
			const timer = setTimeout(() => {
				done({ kind: 'waiting', pause: null });
				void sent.then((outcome) => this.passOn(outcome));
			}, FORM_WAIT_MS);
			void sent.then((outcome) => {
				clearTimeout(timer);
				done(outcome);
			});
		});
	}

	/** The form that sent the stop is not there any more: the outcome is reported like that of any other. */
	passOn(outcome: Outcome): void {
		if (outcome.kind === 'waiting') return;
		this.#report?.({
			confirmed: outcome.kind === 'confirmed' ? [outcome.stop] : [],
			refused: outcome.kind === 'refused' ? [outcome.entry] : [],
			pause: null
		});
	}

	/** Takes a stop out: its owner discards it, or the form has it back. False: it has changed or gone meanwhile. */
	async discard(entry: OutboxEntry): Promise<boolean> {
		const gone = await device.discard(entry);
		this.#changed();
		return gone;
	}
}

export const outbox = new Outbox();

/** How many stops of this account wait; also where the outbox is not started (signing out of a forced new password). */
export const waitingCount = async (user: string): Promise<number> =>
	(await device.list(user).catch(() => [])).length;

/** Asks the browser not to throw the stored data away when space runs low. It decides itself, some ask the user. */
async function askToKeep(): Promise<void> {
	try {
		if (!(await navigator.storage.persisted())) await navigator.storage.persist();
	} catch {
		// Not offered here.
	}
}
