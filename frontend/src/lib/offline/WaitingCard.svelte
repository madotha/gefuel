<script lang="ts">
	import { invalidateAll, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { formatDay } from '#lib/history/stops.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Cell, Icon, ListGroup } from '#lib/ui/index.ts';
	import { outbox } from './outbox.svelte.ts';
	import { inOrder } from './sync.ts';
	import { amountOf, countText, reasonText } from './texts.ts';

	/**
	 * The stops that are only on this device, on the dashboard: how many wait, and every one the user has to look at, with
	 * the reason. They are those of all vehicles, also of one that is no longer there.
	 */
	const waiting = $derived(outbox.entries.filter(({ state }) => state === 'waiting'));
	const refused = $derived(outbox.entries.filter(({ state }) => state === 'refused').sort(inOrder));
	const signedOut = $derived(outbox.pause === 'signed-out');
	/** Everything on the screen is from this device. */
	const offline = $derived(page.data.offline === true);

	async function sync() {
		await outbox.sendNow();
		// Also when nothing could be sent: the server may be back, and the numbers below are old.
		if (page.data.offline === true) await refreshAll();
	}
</script>

{#if refused.length > 0}
	<div class="refused">
		<ListGroup header={m.waiting_refused_title()}>
			{#each refused as entry (entry.id)}
				<Cell
					icon="alert"
					label={`${amountOf(entry)} · ${formatDay(entry.body.occurred_at.slice(0, 10))}`}
					hint={`${entry.vehicle_name}: ${reasonText(entry)}`}
					href={resolve('/history/[id]', { id: entry.id })}
				/>
			{/each}
		</ListGroup>
	</div>
{/if}
{#if waiting.length > 0}
	<section class="card" aria-labelledby="waiting-title">
		<span class="icon"><Icon name="cloud-off" size={22} /></span>
		<div>
			<h2 id="waiting-title">{countText(waiting.length)}</h2>
			<p>
				{signedOut ? m.waiting_sign_in() : m.waiting_text()}
				{#if offline && !signedOut}{m.waiting_numbers_old()}{/if}
			</p>
			{#if signedOut}
				<Button variant="tinted" onclick={() => invalidateAll()}>{m.login_submit()}</Button>
			{:else}
				<Button variant="tinted" disabled={outbox.sending} onclick={sync}>
					{outbox.sending ? m.waiting_sending() : m.waiting_send_now()}
				</Button>
			{/if}
		</div>
	</section>
{/if}

<style>
	.refused :global(section) {
		margin-top: 0;
	}
	section {
		display: flex;
		align-items: flex-start;
		gap: var(--space-3);
		padding: 0.875rem var(--space-4);
	}
	.icon {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 2.5rem;
		height: 2.5rem;
		border-radius: 50%;
		background: var(--warning-bg);
		color: var(--warning-text);
	}
	section > div {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	h2 {
		font-size: var(--text-body);
		font-weight: 600;
	}
	p {
		margin: 2px 0 var(--space-3);
		font-size: var(--text-callout);
		color: var(--text-secondary);
	}
</style>
