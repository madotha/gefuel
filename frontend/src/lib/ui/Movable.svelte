<script lang="ts">
	import { tick, type Snippet } from 'svelte';
	import { desktop } from './desktop.svelte.ts';

	/**
	 * Content that is drawn once and stands in one of several places, e.g. a form in the page on the phone and in the sheet on
	 * the desktop. When the window crosses the line the same elements move: what is typed, unfolded or on its way stays.
	 * Stands before the places in the markup.
	 */
	interface Props {
		/** The place; undefined while it is being drawn. */
		to: HTMLElement | undefined;
		children: Snippet;
	}

	let { to, children }: Props = $props();

	let content: HTMLElement;
	let focused: HTMLElement | null = null;

	// Before the old place disappears, and the focus with it.
	$effect.pre(() => {
		void desktop.current;
		const at = document.activeElement;
		focused = at instanceof HTMLElement && content?.contains(at) ? at : null;
	});

	$effect(() => {
		if (!to || content.parentNode === to) return;
		to.append(content);
		const back = focused;
		focused = null;
		if (back) void tick().then(() => back.focus({ preventScroll: true }));
	});

	// It is elsewhere in the page by then, where its component does not look for it. When its place is gone already, it
	// stays there: the sheet that slides out still shows it.
	// eslint-disable-next-line svelte/no-dom-manipulating -- nothing changes inside it, and moving it is what this is for
	$effect(() => () => content.isConnected && content.remove());
</script>

<div hidden>
	<div class="movable" bind:this={content}>{@render children()}</div>
</div>

<style>
	.movable {
		display: contents;
	}
</style>
