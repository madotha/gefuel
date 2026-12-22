<script lang="ts">
	import type { Snippet } from 'svelte';
	import { scrollY } from 'svelte/reactivity/window';
	import Icon from './Icon.svelte';

	interface Props {
		/** Large title of the page (h1); shown small in the bar once it has scrolled away. */
		title: string;
		/** The button at the start of the bar goes up one level. */
		onback?: () => void;
		backLabel?: string;
		/** Start of the bar instead of the back button: the vehicle switcher. */
		leading?: Snippet;
		/** End of the bar, instead of the small title: what must stay in view, e.g. the vehicle of a stop. */
		trailing?: Snippet;
	}

	let { title, onback, backLabel, leading, trailing }: Props = $props();

	// At the top the bar is only its buttons on the page's wash; glass as soon as content
	// scrolls under it, and the small title when the large one is gone.
	const scrolled = $derived((scrollY.current ?? 0) > 8);
	const titleGone = $derived((scrollY.current ?? 0) > 48);
</script>

<header class={{ glass: scrolled, scrolled }}>
	<div class="bar">
		{#if onback}
			<button type="button" class="back" onclick={onback}>
				<Icon name="back" size={18} weight={2.8} />
				<span>{backLabel}</span>
			</button>
		{:else}
			{@render leading?.()}
		{/if}
		{#if trailing}
			{@render trailing()}
		{:else if titleGone}<span class="small-title" aria-hidden="true">{title}</span>{/if}
	</div>
</header>
<h1 class="page-title">{title}</h1>

<style>
	header {
		position: fixed;
		inset: 0 0 auto var(--nav-width);
		z-index: 10;
		padding: calc(var(--safe-top) + var(--bar-gap)) max(var(--space-4), var(--safe-right))
			var(--bar-gap) max(var(--space-4), var(--safe-left));
		border-bottom: 1px solid transparent;
		--bar-gap: 0.375rem;
	}
	.scrolled {
		border-bottom-color: var(--edge-bar);
		box-shadow: var(--shadow-topbar);
	}
	.bar {
		container-type: inline-size;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
		max-width: var(--content-max);
		min-height: var(--tap);
		margin-inline: auto;
	}
	h1 {
		/* Room for the fixed bar; the page itself starts below the notch. */
		padding-top: calc(var(--tap) - var(--space-4));
	}
	.small-title {
		min-width: 0;
		overflow: hidden;
		font-weight: 700;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.back {
		display: inline-flex;
		align-items: center;
		flex: none;
		gap: var(--space-1);
		min-height: var(--tap);
		padding: 0 var(--space-4) 0 0.625rem;
		border: 0;
		border-radius: var(--radius-pill);
		background: var(--tint);
		color: var(--accent-text);
		font-weight: 700;
		cursor: pointer;
	}
	/* Very large text on a narrow phone: the arrow alone, so what stands at the end keeps its room. The name
	   stays for screen readers. */
	@container (max-width: 15rem) {
		.back:not(:last-child) {
			justify-content: center;
			width: var(--tap);
			padding: 0;
		}
		.back ~ :global(button > svg:first-child) {
			display: none;
		}
		.back:not(:last-child) span {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}
	}
	.back:active {
		opacity: 0.7;
	}
</style>
