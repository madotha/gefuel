import { tick } from 'svelte';
import { goto, refreshAll } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import {
	api,
	BATCH_MAX,
	failureOf,
	redirectFor,
	type NextStop,
	type StationChoice
} from '#lib/api/client.ts';
import { m } from '#lib/paraglide/messages.js';
import { toast, type Report } from '#lib/toast.svelte.ts';
import { fromRef, isCost, isStop, stopsOf, type Entry } from './entry.ts';
import { stopHistory } from './history.svelte.ts';
import { closeEntry } from './open.ts';
import { UNDO_MS } from './remove.ts';
import { doneText, progressText, reportOf, type Ways } from './report.ts';
import { selection } from './selection.svelte.ts';
import {
	allDone,
	emptyOutcome,
	inParts,
	mayHaveArrived,
	newestFirst,
	versionOf,
	type BatchAction,
	type Done,
	type EntryResult,
	type Outcome
} from './selection.ts';

/** The answer about stops without which the consumption would look too low. */
export type GapAnswer = 'mark' | 'just_delete';

/** The person went back at the question: nothing was done. */
class Cancelled extends Error {}

/** So many times a part is sent with new marks while others keep changing the stops after it. */
const TRIES = 5;

/**
 * Actions on several stops and costs: one at a time, in parts of what the server takes at once, and one report about all of it.
 * It outlives the page, so an action goes on when the person goes elsewhere in the app.
 */
class Batch {
	running = $state.raw<{ action: BatchAction; count: number; total: number } | null>(null);
	/** Asked before anything is deleted: were these stops real? */
	question = $state.raw<{ count: number } | null>(null);
	#answer: ((answer: GapAnswer | null) => void) | null = null;
	/** Entries that this app has deleted: an open page of theirs has nothing to load any more. */
	readonly #deleted = new Set<string>();
	/** Deletions without an answer: the entry and the version that was sent. */
	readonly #unanswered = new Map<string, number>();
	/** Where the focus goes when its button is gone. The history sets it. */
	home: (() => void) | null = null;
	/** An action has left nothing selected: on the phone that ends the mode. The history sets it. */
	ended: (() => Promise<void>) | null = null;

	hasDeleted(id: string): boolean {
		return this.#deleted.has(id);
	}

	#ask(count: number): Promise<GapAnswer> {
		return new Promise((done, cancel) => {
			this.#answer = (answer) => (answer === null ? cancel(new Cancelled()) : done(answer));
			this.question = { count };
		});
	}

	/** Null: cancelled. */
	answer(answer: GapAnswer | null): void {
		const answered = this.#answer;
		this.#answer = this.question = null;
		answered?.(answer);
	}

	/**
	 * Deletes the stops and costs, with a request for each kind; the report says what became of both. The question about the consumption comes at most once and before anything is deleted: for one
	 * part the server asks and deletes in one step, for more it is asked about all of them first. The answer then holds for
	 * every part: "leave the stretches out" marks what each part needs, so the consumption is right after every one of them.
	 * `earlier`: entries of the same selection that are deleted already, for the report and the undo.
	 */
	async delete(
		vehicle: string,
		entries: readonly Entry[],
		earlier: Done[] = [],
		answered: GapAnswer | null = null
	): Promise<void> {
		const all = newestFirst(entries);
		const stops = stopsOf(all);
		const outcome = emptyOutcome('delete', earlier);
		let answer = answered;
		await this.#run(vehicle, outcome, all.length, {
			before: async () => {
				if (answer !== null || stops.length <= BATCH_MAX) return;
				const next = await api.gapsWithout(vehicle, stops.map(versionOf));
				if (next.length > 0) answer = await this.#ask(stops.length);
				else {
					answer = 'just_delete';
					outcome.unmarked = true;
				}
			},
			entries: all,
			send: async (part) => {
				const versions = part.map(versionOf);
				if (part.every(isCost)) return api.deleteCosts(vehicle, versions);
				let onGap: 'ask' | 'just_delete' | NextStop[] =
					answer === 'just_delete' ? 'just_delete' : 'ask';
				for (let tries = 1; ; tries += 1) {
					try {
						return await api.deleteFuelStops(vehicle, versions, onGap);
					} catch (caught) {
						const failure = failureOf(caught);
						const next = failure.kind === 'problem' ? failure.nextStops : undefined;
						if (next === undefined || tries === TRIES) throw caught;
						// Nothing was deleted yet.
						answer ??= await this.#ask(stops.length);
						onGap = answer === 'mark' ? next : 'just_delete';
					}
				}
			},
			ways: () => ({
				anyway: () => void this.delete(vehicle, outcome.changed, outcome.done, answer)
			})
		});
	}

	/** Gives the stops another station: name and place, and nothing else. */
	async setStation(
		vehicle: string,
		stops: readonly Entry[],
		station: StationChoice,
		earlier: Done[] = []
	): Promise<void> {
		const outcome = emptyOutcome('station', earlier);
		await this.#run(vehicle, outcome, stops.length, {
			entries: newestFirst(stops.filter(isStop)),
			send: (part) => api.setFuelStopStation(vehicle, part.map(versionOf), station),
			ways: () => ({
				anyway: () => void this.setStation(vehicle, outcome.changed, station, outcome.done)
			})
		});
	}

	/**
	 * Brings back exactly what was deleted. The other way round, from the oldest to the newest: the part that set a mark
	 * takes it back once the stops before it are there again.
	 */
	async restore(vehicle: string, deleted: readonly Done[], earlier: Done[] = []): Promise<void> {
		const outcome = emptyOutcome('restore', earlier);
		const entries = deleted.map(({ entry, version }): Entry => ({ ...entry, version }));
		await this.#run(vehicle, outcome, entries.length, {
			entries: newestFirst(entries).reverse(),
			send: (part) =>
				part.every(isCost)
					? api.restoreCosts(vehicle, part.map(versionOf))
					: api.restoreFuelStops(vehicle, part.map(versionOf)),
			ways: () => ({
				retry: () => {
					const rest = [...outcome.unknown, ...outcome.undone];
					void this.restore(
						vehicle,
						rest.map((entry) => ({ entry, version: entry.version })),
						outcome.done
					);
				}
			})
		});
	}

	async #run(
		vehicle: string,
		outcome: Outcome,
		total: number,
		work: {
			before?: () => Promise<void>;
			entries: readonly Entry[];
			send: (part: Entry[]) => Promise<EntryResult[]>;
			ways: () => Ways;
		}
	): Promise<void> {
		if (this.running !== null || total === 0) return;
		const { action } = outcome;
		const [report, message] = [toast.report, toast.current];
		toast.report = null;
		toast.dismiss();
		// An undo has no bar that could tell how far it is.
		const progress = (count: number) => {
			this.running = { action, count, total };
			if (action === 'restore' && total > BATCH_MAX)
				toast.show({ text: progressText(action, count, total), ms: Infinity });
		};
		progress(0);
		let reload: boolean;
		try {
			let cancelled = false;
			const send = (part: Entry[]) =>
				work.send(part).catch((caught: unknown) => {
					cancelled ||= caught instanceof Cancelled;
					throw caught;
				});
			try {
				await work.before?.();
				await inParts(work.entries, outcome, send, progress, this.#unanswered);
			} catch (caught) {
				cancelled ||= caught instanceof Cancelled;
				// The question before the first part: nothing was sent.
				outcome.failure = failureOf(caught);
				outcome.undone.push(...work.entries);
			}
			if (cancelled) {
				toast.report = report;
				if (message) toast.show(message);
				return;
			}
			reload = await this.#finish(vehicle, outcome, work.ways());
		} finally {
			this.running = null;
		}
		// The rest is not part of the action: "Undo" is on the screen by now, and has to count at once.
		if (reload) {
			// Before the app loads again: a step back in the browser's history would cancel that.
			if (outcome.action !== 'restore' && stopHistory.vehicle === vehicle && selection.size === 0)
				await this.ended?.();
			await Promise.all([stopHistory.refresh(), refreshAll()]);
		}
		await tick();
		if (document.activeElement === null || document.activeElement === document.body) this.home?.();
	}

	/** Says how it went. True: what is on the screen has to be loaded again. */
	async #finish(vehicle: string, outcome: Outcome, ways: Ways): Promise<boolean> {
		const { action, done, changed, gone, unknown, failure } = outcome;
		this.#remember(outcome);
		if (stopHistory.vehicle === vehicle) {
			// What is not done stays selected; what changed meanwhile as it is now.
			selection.drop([...done.map(({ entry }) => entry.id), ...gone.map(({ id }) => id)]);
			changed.forEach((entry) => selection.see(entry));
			if (action === 'delete')
				stopHistory.drop(...done.map(({ entry }) => entry.id), ...gone.map(({ id }) => id));
		}
		const open = page.route.id === '/history/[id]' ? fromRef(page.params.id ?? '').id : undefined;
		if (action === 'delete' && done.some(({ entry }) => entry.id === open)) closeEntry();

		const target = failure && redirectFor(failure);
		if (target) {
			await goto(resolve(target), { invalidateAll: true });
			// Signed out takes everything off the screen; what was done until then is still worth a word.
			toast.show({ text: reportOf(outcome)?.title ?? '', ms: 20_000 });
			return false;
		}
		if (action === 'delete' && done.length > 0)
			ways.undo = () => void this.restore(vehicle, outcome.done);
		if (allDone(outcome))
			toast.show({
				text: doneText(outcome),
				...(ways.undo ? { action: { label: m.action_undo(), run: ways.undo } } : {}),
				ms: ways.undo ? UNDO_MS : undefined
			});
		else {
			toast.dismiss();
			const report: Report | null = reportOf(outcome, ways);
			toast.report = report && { ...report, onclosed: () => this.home?.() };
		}
		return unknown.length > 0 || done.length + changed.length + gone.length > 0 || failure !== null;
	}

	#remember({ action, done, unknown, failure }: Outcome): void {
		for (const { entry } of done) {
			if (action === 'delete') this.#deleted.add(entry.id);
			else if (action === 'restore') this.#deleted.delete(entry.id);
			this.#unanswered.delete(entry.id);
		}
		if (action === 'delete' && failure !== null && mayHaveArrived(failure))
			for (const { id, version } of unknown) this.#unanswered.set(id, version);
	}
}

export const batch = new Batch();
