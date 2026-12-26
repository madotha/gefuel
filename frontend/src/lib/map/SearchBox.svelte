<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';
	import { TYPING_MS } from './search.svelte.ts';

	/** The field that searches places and stations. */
	interface Props {
		text: string;
		/** Something was typed: look for it after this many milliseconds. */
		onsearch: (wait: number) => void;
	}

	let { text = $bindable(), onsearch }: Props = $props();
</script>

<div class="search">
	<Icon name="search" size={20} />
	<input
		type="search"
		aria-label={m.map_search()}
		placeholder={m.map_search()}
		maxlength={100}
		autocomplete="off"
		enterkeyhint="search"
		bind:value={text}
		oninput={() => onsearch(TYPING_MS)}
		onkeydown={(event) => {
			if (event.key !== 'Enter' || event.isComposing) return;
			onsearch(0);
			// The keyboard goes, the results can be seen.
			event.currentTarget.blur();
		}}
	/>
</div>

<style>
	.search {
		position: relative;
		color: var(--text-secondary);
	}
	.search > :global(svg) {
		position: absolute;
		inset: calc(50% - 10px) auto auto var(--space-3);
		pointer-events: none;
	}
	input {
		appearance: none;
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--space-3) 0 2.5rem;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font-size: var(--input-size);
	}
	input::placeholder {
		color: var(--text-secondary);
		opacity: 1;
	}
	input:focus-visible {
		border-color: var(--focus);
		outline-width: 2px;
		outline-offset: 0;
	}
</style>
