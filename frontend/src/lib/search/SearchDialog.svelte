<script lang="ts">
	import { beforeNavigate } from '$app/navigation';
	import type { Me } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { desktop, Icon } from '#lib/ui/index.ts';
	import { countText, rowsFor } from './rows.ts';
	import { search, seenBy } from './search.svelte.ts';
	import SearchField from './SearchField.svelte';

	/** The search as a small window over the page: the arrow keys choose, Enter opens. */
	let { me, sso }: { me: Me; sso: boolean } = $props();

	const id = $props.id();
	let dialog: HTMLDialogElement;
	let text = $state('');
	let at = $state(0);

	const found = $derived(rowsFor(text, seenBy(me, sso), desktop.current, true));
	const chosen = $derived(Math.min(at, found.rows.length - 1));

	$effect(() => {
		if (search.open && !dialog.open) {
			text = '';
			at = 0;
			dialog.showModal();
		} else if (!search.open && dialog.open) dialog.close();
	});
	$effect(() => () => void (search.open = false));
	beforeNavigate(({ shallow }) => {
		if (!shallow) search.open = false;
	});

	const close = () => (search.open = false);

	function choose(index: number) {
		const row = found.rows[index];
		if (!row) return;
		// First, so the focus goes back to the page before the page changes.
		search.open = false;
		dialog.close();
		row.go();
	}

	function keys(event: KeyboardEvent) {
		if (event.isComposing) return;
		const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };
		const step = steps[event.key];
		const count = found.rows.length;
		if (step !== undefined) at = (chosen + step + count) % count;
		else if (event.key === 'Enter') {
			// The cross has an Enter of its own.
			if (!(event.target instanceof HTMLInputElement)) return;
			if (!event.repeat) choose(chosen);
		} else if (event.key === 'Escape') close();
		else return;
		event.preventDefault();
		// What lies below has its own use for these keys.
		event.stopPropagation();
	}

	// The chosen row is in view.
	$effect(() => {
		const row = found.rows[chosen];
		if (search.open && row)
			document.getElementById(`${id}-${row.id}`)?.scrollIntoView({ block: 'nearest' });
	});
</script>

<!-- A click on the dialog itself is a click beside the window. -->
<dialog
	bind:this={dialog}
	aria-label={m.search_title()}
	onkeydown={keys}
	oncancel={(event) => {
		event.preventDefault();
		close();
	}}
	onclose={() => {
		if (!dialog.open) close();
	}}
	onclick={(event) => {
		if (event.target === dialog) close();
	}}
>
	{#if search.open}
		<div class="panel">
			<!-- The window is opened to type in it. -->
			<SearchField
				label={m.search_anything()}
				autofocus
				role="combobox"
				aria-expanded="true"
				aria-autocomplete="list"
				aria-controls="{id}-list"
				aria-activedescendant={`${id}-${found.rows[chosen]?.id}`}
				oninput={() => (at = 0)}
				bind:text
			/>
			<p class="visually-hidden" role="status">{text.trim() === '' ? '' : countText(found)}</p>
			{#if found.none}
				<p class="none"><strong>{m.search_none()}</strong> {m.search_none_text()}</p>
			{/if}
			<ul id="{id}-list" role="listbox" aria-label={m.search_results()}>
				{#each found.rows as row, index (row.id)}
					<!-- The field has the keys. -->
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<li
						id="{id}-{row.id}"
						role="option"
						aria-selected={index === chosen}
						onclick={() => choose(index)}
						onpointermove={() => (at = index)}
					>
						<span class="slot"><Icon name={row.icon} size={18} /></span>
						<span class="text">
							<span class="name">{row.title}</span>
							{#if row.detail}<span class="detail">{row.detail}</span>{/if}
						</span>
						{#if index === chosen}<kbd aria-hidden="true">↵</kbd>{/if}
					</li>
				{/each}
			</ul>
		</div>
	{/if}
</dialog>

<style>
	dialog {
		width: min(34rem, calc(100% - 2 * var(--space-4)));
		max-height: min(34rem, 80dvh);
		margin: 12dvh auto auto;
		padding: 0;
		border: 1px solid var(--edge-sheet);
		border-radius: var(--radius-hero);
		background: var(--glass-sheet-solid);
		color: var(--text);
		box-shadow: 0 1.5rem 4rem rgb(0 0 0 / 0.3);
		overflow: hidden;
	}
	dialog::backdrop {
		background: var(--scrim);
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		max-height: inherit;
		padding: var(--space-3);
	}
	.panel > :global(.field) {
		flex: none;
	}
	.none {
		padding: var(--space-1) var(--space-2) 0;
		font-size: var(--text-callout);
	}
	ul {
		min-height: 0;
		margin: 0;
		padding: 0;
		list-style: none;
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.625rem;
		min-height: var(--tap);
		padding: 0.375rem 0.625rem 0.375rem 0.5rem;
		border-radius: var(--space-3);
		cursor: pointer;
	}
	/* The tint, and a bar for eyes that do not see the tint. */
	li[aria-selected='true'] {
		background: var(--tint);
		color: var(--accent-text);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.slot {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: 1.875rem;
		height: 1.875rem;
		border-radius: 0.5rem;
		background: var(--tint);
		color: var(--accent-text);
	}
	li[aria-selected='true'] .slot {
		background: var(--surface);
	}
	.text {
		display: flex;
		flex: 1;
		flex-direction: column;
		min-width: 0;
		line-height: 1.25;
		overflow-wrap: anywhere;
	}
	.name {
		font-weight: 600;
	}
	.detail {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
	@media (forced-colors: active) {
		li[aria-selected='true'] {
			outline: 2px solid Highlight;
			outline-offset: -2px;
		}
	}
</style>
