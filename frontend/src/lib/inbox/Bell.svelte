<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { leaveThen } from '#lib/leave.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { Icon } from '#lib/ui/index.ts';
	import { inbox } from './inbox.svelte.ts';
	import { bellText } from './rules.ts';

	/** The way to the inbox, with a number only while something is unread. On the phone a page, on the desktop the sheet beside the page. */
	let { sheet = false }: { sheet?: boolean } = $props();

	const number = $derived(bellText(inbox.unread));
	const label = $derived(
		// It holds the number just as it is shown.
		number === '' ? m.inbox_title() : m.inbox_bell({ count: number })
	);

	function toggle() {
		// The page shows them already.
		if (page.url.pathname === resolve('/inbox')) return;
		// A plan that was opened from it lies on top, and may ask first.
		if (page.state.inbox === true) leaveThen(() => history.back());
		else void pushState('', { ...page.state, inbox: true });
	}
</script>

{#snippet content()}
	<Icon name="bell" size={22} weight={2.1} />
	{#if number}<span class="count" aria-hidden="true">{number}</span>{/if}
{/snippet}

{#if sheet}
	<button
		type="button"
		data-inbox-bell
		data-tip={m.inbox_title()}
		aria-label={label}
		aria-expanded={page.state.inbox === true}
		onclick={toggle}
	>
		{@render content()}
	</button>
{:else}
	<a href={resolve('/inbox')} aria-label={label}>{@render content()}</a>
{/if}

<style>
	a,
	button {
		position: relative;
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--tint);
		color: var(--accent-text);
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	:is(a, button):active {
		opacity: 0.7;
	}
	.count {
		position: absolute;
		top: -0.125rem;
		inset-inline-end: -0.125rem;
		min-width: 1.25rem;
		padding: 0 0.3125rem;
		border-radius: var(--radius-pill);
		background: var(--danger-fill);
		color: var(--on-danger);
		font-size: var(--text-caption);
		font-weight: 700;
		line-height: 1.25rem;
		text-align: center;
	}
</style>
