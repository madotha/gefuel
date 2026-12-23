<script lang="ts">
	import { pushState } from '$app/navigation';
	import { page } from '$app/state';
	import type { Vehicle } from '#lib/api/client.ts';
	import StopDetails from '#lib/history/StopDetails.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, InfoCard, Notice, Sheet } from '#lib/ui/index.ts';
	import { canLog } from '#lib/vehicles/vehicles.ts';
	import { savedStops, type SavedStops } from './cache.ts';
	import { outbox } from './outbox.svelte.ts';
	import { waitingStops } from './provisional.ts';
	import type { OutboxEntry } from './store.ts';
	import { reasonText } from './texts.ts';

	/** The page of a stop that is only on this device: what was typed, why it waits, and what can be done. */
	interface Props {
		entry: OutboxEntry;
		vehicles: Vehicle[] | null;
		oncorrect: () => void;
		/** The user wants it gone; called when the question is closed. */
		ondiscard: () => void | Promise<void>;
	}

	let { entry, vehicles, oncorrect, ondiscard }: Props = $props();

	let known = $state.raw<SavedStops | null>(null);
	$effect(() => {
		const [user, vehicle] = [entry.user, entry.vehicle];
		void savedStops(user, vehicle).then((stops) => (known = stops));
	});

	const waiting = $derived(
		waitingStops(
			outbox.entries.filter((other) => other.vehicle === entry.vehicle),
			known
		).find((other) => other.entry.id === entry.id) ?? waitingStops([entry], known)[0]
	);
	const vehicle = $derived(
		vehicles?.find(({ id }) => id === entry.vehicle) ?? {
			name: entry.vehicle_name,
			currency: entry.vehicle_currency
		}
	);
	const refused = $derived(entry.state === 'refused');
	const correctable = $derived(refused && (vehicles?.some(canLog) ?? false));

	function discard() {
		addEventListener('popstate', () => setTimeout(ondiscard), { once: true });
		history.back();
	}
</script>

{#if refused}
	<Notice tone="warning">{reasonText(entry)}</Notice>
{:else}
	<div class="state">
		<InfoCard icon="cloud-off" title={m.waiting_status()} text={m.waiting_text_stop()} />
		<Button variant="tinted" disabled={outbox.sending} onclick={() => outbox.sendNow()}>
			{outbox.sending ? m.waiting_sending() : m.waiting_send_now()}
		</Button>
	</div>
{/if}

<StopDetails stop={waiting.stop} {vehicle} {waiting} />

{#if refused}
	<div class="end">
		{#if correctable}
			<Button size="large" onclick={oncorrect}>{m.waiting_correct()}</Button>
		{/if}
		<Button
			variant="danger"
			size="large"
			onclick={() => pushState('', { ...page.state, discardWaiting: true })}
		>
			{m.action_discard()}
		</Button>
	</div>
{/if}

<Sheet
	open={page.state.discardWaiting === true}
	title={m.waiting_discard_title()}
	closeLabel={m.action_close()}
	onclose={() => history.back()}
>
	<p>{entry.unanswered ? m.stop_discard_sent() : m.waiting_discard_text()}</p>
	<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
	<Button variant="tinted" onclick={() => history.back()}>{m.waiting_discard_stay()}</Button>
</Sheet>

<style>
	.state,
	.end {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	.state {
		align-items: flex-start;
		margin-bottom: var(--space-4);
	}
	.state > :global(section) {
		align-self: stretch;
	}
	.end {
		margin-top: var(--space-5);
	}
</style>
