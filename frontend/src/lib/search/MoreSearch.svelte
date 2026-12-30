<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { Me } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, ListGroup } from '#lib/ui/index.ts';
	import { countText, rowsFor } from './rows.ts';
	import { seenBy } from './search.svelte.ts';
	import SearchField from './SearchField.svelte';

	/** The search at the top of "More" on the phone. While something is typed, what it finds takes the place of the page. */
	let { me, sso, children }: { me: Me; sso: boolean; children: Snippet } = $props();

	let text = $state('');
	const searching = $derived(text.trim() !== '');
	const found = $derived(rowsFor(text, seenBy(me, sso), false));

	function keys(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
		if (event.key === 'Escape' && text !== '') {
			event.preventDefault();
			text = '';
		} else if (event.key === 'Enter' && !event.isComposing) {
			// The keyboard goes, and what was found can be seen.
			event.currentTarget.blur();
		}
	}
</script>

<div role="search">
	<SearchField label={m.search_settings()} enterkeyhint="search" onkeydown={keys} bind:text />
</div>
<p class="visually-hidden" role="status">{searching ? countText(found) : ''}</p>

{#if searching}
	<ListGroup
		header={found.none ? m.search_none() : undefined}
		footer={found.none ? m.search_none_text() : undefined}
	>
		{#each found.rows as row (row.id)}
			<Cell
				icon={row.icon}
				label={row.title}
				hint={row.detail}
				onclick={() => {
					// What it leads to may be on this page, below the field.
					text = '';
					row.go();
				}}
			/>
		{/each}
	</ListGroup>
{:else}
	{@render children()}
{/if}
