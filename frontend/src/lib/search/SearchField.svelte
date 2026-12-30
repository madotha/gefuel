<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';
	import { m } from '#lib/paraglide/messages.js';
	import { Icon } from '#lib/ui/index.ts';

	/** The field of the search, with a cross to empty it. */
	interface Props extends HTMLInputAttributes {
		text: string;
		label: string;
	}

	let { text = $bindable(), label, ...rest }: Props = $props();

	let input: HTMLInputElement;
	export const focus = (): void => input.focus();

	function clear() {
		text = '';
		input.focus();
	}
</script>

<div class="field">
	<Icon name="search" size={20} />
	<input
		bind:this={input}
		type="search"
		aria-label={label}
		placeholder={label}
		maxlength={100}
		autocomplete="off"
		autocapitalize="off"
		spellcheck="false"
		bind:value={text}
		{...rest}
	/>
	{#if text !== ''}
		<button type="button" aria-label={m.history_search_clear()} onclick={clear}>
			<Icon name="close" size={16} weight={2.6} />
		</button>
	{/if}
</div>

<style>
	.field {
		position: relative;
		color: var(--text-secondary);
	}
	.field > :global(svg) {
		position: absolute;
		inset: calc(50% - 10px) auto auto var(--space-3);
		pointer-events: none;
	}
	input {
		appearance: none;
		width: 100%;
		min-height: var(--tap);
		padding: 0 var(--tap) 0 2.5rem;
		border: 1px solid var(--field-border);
		border-radius: var(--radius-field);
		background: var(--field-bg);
		color: var(--text);
		font-size: var(--input-size);
	}
	input::-webkit-search-cancel-button {
		display: none;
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
	button {
		position: absolute;
		inset: 0 0 0 auto;
		display: flex;
		align-items: center;
		justify-content: center;
		width: var(--tap);
		border: 0;
		background: transparent;
		color: var(--text-secondary);
		cursor: pointer;
	}
</style>
