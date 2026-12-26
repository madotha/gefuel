<script lang="ts">
	import type { Snippet } from 'svelte';
	import { scrollY } from 'svelte/reactivity/window';
	import { desktop } from './desktop.svelte.ts';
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
		/** On the phone at the very end of the bar, always: the bell. */
		end?: Snippet;
		/** The page is a section of "More": on the desktop the list beside it takes the place of the back button. */
		section?: boolean;
		/** On the phone at the end of the title's line, below it when the text is very large. */
		aside?: Snippet;
		/** On the desktop at the end of the title's line: the page's main action. */
		action?: Snippet;
		/** On the desktop right after the title of such a line, e.g. that the vehicle can only be looked at. */
		badge?: Snippet;
		/** On the desktop the page has its title elsewhere, e.g. on its teal card. */
		titleElsewhere?: boolean;
	}

	let {
		title,
		onback,
		backLabel,
		leading,
		trailing,
		end,
		section = false,
		aside,
		action,
		badge,
		titleElsewhere = false
	}: Props = $props();

	// At the top the bar is only its buttons on the page's wash; glass as soon as content
	// scrolls under it, and the small title when the large one is gone.
	const scrolled = $derived((scrollY.current ?? 0) > 8);
	const titleGone = $derived((scrollY.current ?? 0) > 48);
</script>

<!-- On the desktop the bar scrolls away with the page: the sidebar has the navigation and the vehicles. -->
<header
	class={{
		glass: scrolled && !desktop.current,
		scrolled,
		empty: trailing === undefined && (section || onback === undefined)
	}}
>
	<div class="bar">
		{#if onback}
			<button type="button" class="back" onclick={onback}>
				<Icon name="back" size={18} weight={2.8} />
				<span>{backLabel}</span>
			</button>
		{:else}
			<span class="leading">{@render leading?.()}</span>
		{/if}
		{#if trailing}
			{@render trailing()}
		{:else if titleGone}<span class="small-title" aria-hidden="true">{title}</span>{/if}
		{#if end && !desktop.current}{@render end()}{/if}
	</div>
</header>
{#if desktop.current && titleElsewhere}
	<!-- The page's own h1 stands elsewhere. -->
{:else if desktop.current && action}
	<div class="title-line">
		<div class="title-start">
			<h1 class={['page-title', { section }]}>{title}</h1>
			{@render badge?.()}
		</div>
		{@render action()}
	</div>
{:else if !desktop.current && aside}
	<div class="aside-line">
		<h1 class={['page-title', { section }]}>{title}</h1>
		{@render aside()}
	</div>
{:else}
	<h1 class={['page-title', { section }]}>{title}</h1>
{/if}

<style>
	header {
		position: fixed;
		/* While its page moves it lies in the page, not in the window (src/lib/motion/turn.ts). */
		inset: var(--page-scrolled, 0px) 0 auto var(--nav-width);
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
	.leading {
		display: contents;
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
	.aside-line {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 0 var(--space-3);
		margin-bottom: var(--space-3);
	}
	.aside-line h1 {
		margin-bottom: 0;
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
	@media (min-width: 1100px) {
		header {
			position: static;
			margin-bottom: var(--space-2);
			padding: 0;
			border: 0;
			box-shadow: none;
		}
		.empty,
		.leading,
		.small-title {
			display: none;
		}
		.bar {
			max-width: none;
		}
		.back {
			margin-inline-start: -0.5rem;
			padding-inline: 0.375rem var(--space-3);
			border-radius: var(--space-3);
			background: transparent;
		}
		h1 {
			padding-top: 0;
		}
		.section {
			font-size: 1.75rem;
			line-height: 1.6;
		}
		.title-line {
			display: flex;
			align-items: center;
			justify-content: space-between;
			gap: var(--space-4);
			margin-bottom: var(--space-4);
		}
		.title-start {
			display: flex;
			align-items: center;
			gap: var(--space-3);
			min-width: 0;
		}
		.title-start > :global(.pill) {
			flex: none;
		}
		.title-line h1 {
			min-width: 0;
			margin: 0;
		}
	}
</style>
