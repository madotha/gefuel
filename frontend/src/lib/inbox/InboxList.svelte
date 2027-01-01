<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { redirectFor, type InboxEntry } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { onPullRefresh } from '#lib/pwa/refresh.ts';
	import { openPlan } from '#lib/plans/open.svelte.ts';
	import { Button, Icon, IconSlot, Notice } from '#lib/ui/index.ts';
	import { inbox } from './inbox.svelte.ts';
	import { entryText, type Target } from './texts.ts';

	/**
	 * The entries of the inbox, on its page and in the sheet of the desktop. They are read by being seen: marked when this goes away.
	 * Nothing is done here; a tap leads to what an entry is about.
	 */
	let { small = false }: { small?: boolean } = $props();

	$effect(() => inbox.show());
	onPullRefresh(() => inbox.load());

	$effect(() => {
		const target = inbox.failure && redirectFor(inbox.failure);
		if (target) void goto(resolve(target), { invalidateAll: true });
	});

	// Asked anew with each loading: the app may stay open over midnight.
	const today = $derived.by(() => {
		void inbox.entries;
		return localDate();
	});
	const groups = $derived.by(() => {
		const [recent, earlier]: InboxEntry[][] = [[], []];
		for (const entry of inbox.entries ?? [])
			(inbox.isFresh(entry.id) ? recent : earlier).push(entry);
		return [
			{ title: m.inbox_new(), fresh: true, entries: recent },
			{ title: m.inbox_earlier(), fresh: false, entries: earlier }
		].filter(({ entries }) => entries.length > 0);
	});

	const addressOf = (target: Target): string | undefined =>
		target?.to === 'cost'
			? resolve('/history/[id]', { id: `cost-${target.cost}` })
			: target?.to === 'vehicle'
				? resolve('/vehicles/[id]', { id: target.vehicle })
				: target?.to === 'keys'
					? `${resolve('/settings')}#access-keys`
					: undefined;
</script>

{#snippet row(entry: InboxEntry, fresh: boolean)}
	{const text = $derived(entryText(entry, today))}
	{const href = $derived(addressOf(text.target))}
	{#snippet content()}
		<span class={['dot', { fresh }]}></span>
		{#if !small}<span class="icon"><IconSlot name={text.icon} /></span>{/if}
		<span class="text">
			<span class="title">
				{#if fresh}<span class="visually-hidden">{m.inbox_unread()} </span>{/if}{text.title}
			</span>
			{#if text.line}<span class="line">{text.line}</span>{/if}
			<span class="day below">{text.day}</span>
		</span>
		<span class="day beside">{text.day}</span>
		<span class="go">
			{#if text.target}<Icon name="right" size={16} weight={2.4} />{/if}
		</span>
	{/snippet}
	<li>
		{#if text.target?.to === 'plan'}
			{const target = $derived(text.target)}
			<button
				type="button"
				class={['row', { resolved: text.resolved }]}
				aria-haspopup="dialog"
				onclick={(event) => openPlan(target.vehicle, target.plan, event.currentTarget)}
			>
				{@render content()}
			</button>
		{:else if href}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
			<a class="row" {href}>{@render content()}</a>
		{:else}
			<div class="row">{@render content()}</div>
		{/if}
	</li>
{/snippet}

{#if inbox.failure}
	<Notice tone={inbox.entries ? 'info' : 'error'}>
		{inbox.failure.kind === 'network' ? m.inbox_offline() : failureMessage(inbox.failure)}
	</Notice>
	<div><Button variant="tinted" onclick={() => inbox.load()}>{m.action_retry()}</Button></div>
{/if}
{#if inbox.entries === null}
	{#if !inbox.failure}<p class="quiet" role="status">{m.inbox_loading()}</p>{/if}
{:else if inbox.entries.length === 0}
	<div class="empty">
		<IconSlot name="bell" />
		<p class="title">{m.inbox_empty()}</p>
		<p class="quiet">{m.inbox_empty_text()}</p>
	</div>
{:else}
	{#each groups as group (group.fresh)}
		<section>
			<h2>{group.title}</h2>
			<ul class="card">
				{#each group.entries as entry (entry.id)}{@render row(entry, group.fresh)}{/each}
			</ul>
		</section>
	{/each}
	<p class="note">{m.inbox_note()}</p>
{/if}

<style>
	section {
		margin-bottom: var(--space-4);
	}
	h2 {
		margin-bottom: var(--space-2);
		padding-inline: var(--space-1);
		font-size: var(--text-heading);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
		overflow: hidden;
	}
	li {
		position: relative;
	}
	li:not(:first-child)::before {
		content: '';
		position: absolute;
		top: 0;
		inset-inline: var(--space-4) 0;
		border-top: 0.5px solid var(--separator);
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: 100%;
		min-height: 3.5rem;
		padding: var(--space-2) var(--space-3);
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: start;
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	button.row {
		cursor: pointer;
	}
	:is(a, button).row:active {
		background: var(--tint);
	}
	.row:focus-visible {
		outline-offset: -3px;
		border-radius: var(--radius);
	}
	.dot {
		flex: none;
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
	}
	.dot.fresh {
		background: var(--accent-text);
	}
	.icon {
		display: flex;
		flex: none;
	}
	.icon > :global(span) {
		width: min(2.25rem, 12vw);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		overflow-wrap: anywhere;
		hyphens: auto;
	}
	.title {
		font-weight: 600;
	}
	.line,
	.day {
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.beside {
		flex: none;
		align-self: flex-start;
		padding-top: 0.25rem;
	}
	.below {
		display: none;
	}
	/* The smallest phones: long words need the width. */
	@media (max-width: 23rem) {
		.beside {
			display: none;
		}
		.below {
			display: block;
		}
	}
	.go {
		display: flex;
		flex: none;
		width: 1rem;
		color: var(--text-secondary);
	}
	.resolved .title {
		color: var(--text-secondary);
		font-weight: 400;
	}
	.empty {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--space-3);
		padding: var(--space-6) var(--space-4);
		text-align: center;
	}
	.quiet,
	.note {
		color: var(--text-secondary);
	}
	.note {
		padding-inline: var(--space-1);
		font-size: var(--text-footnote);
	}
	@media (forced-colors: active) {
		.dot.fresh {
			background: CanvasText;
		}
	}
</style>
