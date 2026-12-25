<script lang="ts">
	import { SvelteSet } from 'svelte/reactivity';
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { failureOf, redirectFor, type FuelStop, type NextStop } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import DiscardSheet from '#lib/offline/DiscardSheet.svelte';
	import { outbox } from '#lib/offline/outbox.svelte.ts';
	import type { OutboxEntry } from '#lib/offline/store.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.ts';
	import GapSheet from './GapSheet.svelte';
	import { offerUndo, reloadStops, removeStop } from './remove.ts';
	import { rows } from './rows.svelte.ts';

	/**
	 * Deletes an entry right in the list, the way its page does: at once, with an undo; only a gap in the consumption asks first.
	 * A stop that waits on this device is thrown away after a question. What goes wrong is a message, for there is no page to say it on.
	 */
	interface Props {
		vehicleId: string;
	}

	let { vehicleId }: Props = $props();

	let gap = $state.raw<{ vehicle: string; stop: FuelStop; next: NextStop; again: boolean } | null>(
		null
	);
	let waiting = $state.raw<OutboxEntry | null>(null);
	let working = false;
	/** Deletions without an answer: "not there" then means that they arrived. */
	const unanswered = new SvelteSet<string>();

	export const busy = (): boolean => working;

	export function remove(stop: FuelStop): void {
		const entry = rows.waitingOf(stop)?.entry;
		if (entry === undefined) void send(vehicleId, stop, 'ask');
		else {
			waiting = entry;
			void pushState('', { ...page.state, discardWaiting: true });
		}
	}

	let closing = false;
	function close(next?: () => void) {
		// Escape and a tap at the same time must not go back twice.
		if (closing) return;
		closing = true;
		addEventListener(
			'popstate',
			() => {
				closing = false;
				if (next) setTimeout(next);
			},
			{ once: true }
		);
		history.back();
	}

	async function send(vehicle: string, stop: FuelStop, onGap: 'ask' | 'just_delete' | NextStop) {
		if (working) return;
		working = true;
		try {
			await removeStop(vehicle, stop, onGap);
		} catch (caught) {
			const problem = failureOf(caught);
			if (problem.kind === 'problem' && problem.nextStop) {
				// Gone elsewhere meanwhile: the stop is still there, and there is no list to ask over.
				if (page.route.id !== '/history' || Object.keys(page.state).length > 0) return;
				gap = { vehicle, stop, next: problem.nextStop, again: onGap !== 'ask' };
				void pushState('', { deleteStop: true });
				return;
			}
			const target = redirectFor(problem);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			const code = problem.kind === 'problem' ? problem.code : '';
			if (code === 'not_found' && unanswered.delete(stop.id)) offerUndo(vehicle, stop);
			else if (code === 'not_found') toast.show({ text: m.detail_gone_card() });
			else {
				if (problem.kind === 'network') unanswered.add(stop.id);
				// May only read now: the list is drawn anew without the swipe.
				if (code === 'forbidden') void refreshAll();
				toast.show({
					text: code === 'forbidden' ? m.detail_no_access() : failureMessage(problem),
					ms: 12_000
				});
				return;
			}
		} finally {
			working = false;
		}
		await reloadStops();
	}

	function answer(onGap: 'just_delete' | NextStop) {
		if (gap === null) return;
		const { vehicle, stop } = gap;
		close(() => void send(vehicle, stop, onGap));
	}

	async function discard() {
		try {
			if (waiting) await outbox.discard(waiting);
		} catch {
			toast.show({ text: m.waiting_store_failed(), ms: 12_000 });
		}
	}
</script>

{#if gap}
	<GapSheet
		open={page.state.deleteStop === true}
		next={gap.next}
		again={gap.again}
		onanswer={answer}
		oncancel={() => close()}
	/>
{/if}
{#if waiting}<DiscardSheet entry={waiting} ondiscard={discard} />{/if}
