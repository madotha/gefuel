<script lang="ts">
	import type { Snippet } from 'svelte';
	import Logo from './Logo.svelte';

	interface Props {
		title: string;
		text: string;
		/** The way out of the empty state: one `light`, `large` button, below it a `ghost` one for another way. */
		action?: Snippet;
	}

	let { title, text, action }: Props = $props();
</script>

<section class="hero">
	<Logo />
	<h2>{title}</h2>
	<p>{text}</p>
	{#if action}<div class="action">{@render action()}</div>{/if}
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: 0.625rem;
		padding: 1.375rem var(--space-5) var(--space-5);
	}
	h2 {
		margin-top: 0.375rem;
		font-size: 1.875rem;
		font-weight: 800;
		line-height: 1.1;
		letter-spacing: -0.02em;
		overflow-wrap: anywhere;
	}
	p {
		font-weight: 500;
		overflow-wrap: anywhere;
	}
	.action {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		margin-top: var(--space-2);
	}
	@media (min-width: 1100px) {
		.action {
			max-width: 20rem;
		}
	}
</style>
