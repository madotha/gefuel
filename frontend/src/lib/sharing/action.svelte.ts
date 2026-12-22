import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { failureOf, redirectFor, type Failure } from '#lib/api/client.ts';
import { failureMessage, fieldMessage } from '#lib/api/messages.ts';

/** Handles a refusal itself: a text replaces the message, `true` says that nothing is left to say. */
type Refused = (failure: Failure) => string | boolean | Promise<string | boolean>;

/** One thing after the other that a page or sheet does on the server, with the step-up in between where it is asked for. */
export class ServerAction {
	busy = $state(false);
	/** Why the last one was refused. */
	message = $state('');
	/** Set while the user has to confirm who they are; it runs the same thing again. */
	retry = $state.raw<(() => Promise<void>) | null>(null);

	#onrefused: Refused;

	constructor(onrefused: Refused = () => false) {
		this.#onrefused = onrefused;
	}

	run = async (action: () => Promise<void>): Promise<void> => {
		if (this.busy) return;
		this.busy = true;
		this.message = '';
		try {
			await action();
			this.retry = null;
		} catch (caught) {
			const failure = failureOf(caught);
			if (failure.kind === 'problem' && failure.code === 'reauthentication_required') {
				this.retry = () => this.run(action);
				return;
			}
			this.retry = null;
			const target = redirectFor(failure);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const handled = await this.#onrefused(failure);
			if (handled === true) return;
			this.message = typeof handled === 'string' ? handled : refusalText(failure);
		} finally {
			this.busy = false;
		}
	};

	/** The step-up was cancelled, or something else was opened. */
	reset = (): void => {
		this.retry = null;
		this.message = '';
	};
}

/** These forms have no fields to mark: the first rejected one is named in the message. */
export function refusalText(failure: Failure): string {
	if (failure.kind === 'validation' && failure.errors.length > 0) {
		const [{ field, code }] = failure.errors;
		return fieldMessage(field, code);
	}
	return failureMessage(failure);
}
