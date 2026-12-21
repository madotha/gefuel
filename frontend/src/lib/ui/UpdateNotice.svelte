<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { applyUpdate, update } from '#lib/pwa/update.svelte.ts';
	import Button from './Button.svelte';
</script>

{#if update.waiting}
	<div class="update" role="status">
		<span>{m.update_available()}</span>
		<Button onclick={applyUpdate}>{m.update_reload()}</Button>
	</div>
{/if}

<style>
	.update {
		position: fixed;
		left: calc(var(--space-4) + var(--nav-width));
		right: var(--space-4);
		bottom: calc(var(--space-4) + max(var(--nav-bottom), var(--safe-bottom)));
		z-index: 20;
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: var(--space-2) var(--space-4);
		max-width: 32rem;
		margin: 0 auto;
		padding: var(--space-3) var(--space-4);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--text);
		box-shadow: var(--shadow-sheet);
		font-size: var(--text-callout);
	}
</style>
