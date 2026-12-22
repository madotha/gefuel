<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from './Icon.svelte';
	import { currentViewport, keyboardInset } from './keyboard.ts';

	interface Props {
		open: boolean;
		title: string;
		closeLabel: string;
		/** Escape, the scrim or the close button: the caller sets `open` to false. */
		onclose: () => void;
		/**
		 * Gets the focus back on closing. Safari does not focus a clicked button, so the
		 * browser alone would not find its way back.
		 */
		returnFocus?: HTMLElement | null;
		children: Snippet;
	}

	let { open, title, closeLabel, onclose, returnFocus = null, children }: Props = $props();

	const id = $props.id();
	let dialog: HTMLDialogElement;
	let heading = $state<HTMLElement>();

	// A native modal dialog: the page behind it is inert and it lies above everything else.
	$effect(() => {
		if (open && !dialog.open) {
			dialog.showModal();
			// On the title, not on the first button: a screen reader starts at the top, and a
			// tap on a phone shows no focus ring.
			heading?.focus();
		} else if (!open && dialog.open) {
			dialog.close();
			returnFocus?.focus();
		}
	});

	// The sheet stands on the on-screen keyboard, in the part of the window that is left. `--room`: its largest height,
	// for a long list inside that scrolls by itself.
	$effect(() => {
		if (!open) return;
		const visual = window.visualViewport;
		const follow = () => {
			const viewport = currentViewport();
			const inset = keyboardInset(viewport);
			const room = inset > 0 ? viewport.visualHeight - 8 : viewport.visualHeight * 0.88;
			dialog.style.setProperty('--room', `${room}px`);
			dialog.style.marginBottom = inset > 0 ? `${inset}px` : '';
			dialog.classList.toggle('on-keyboard', inset > 0);
		};
		follow();
		visual?.addEventListener('resize', follow);
		visual?.addEventListener('scroll', follow);
		return () => {
			visual?.removeEventListener('resize', follow);
			visual?.removeEventListener('scroll', follow);
			dialog.style.marginBottom = '';
		};
	});

	/** Tab stays inside the sheet instead of going on to the browser's own controls. */
	function keepFocus(event: KeyboardEvent) {
		if (event.key !== 'Tab') return;
		const stops = [
			...dialog.querySelectorAll<HTMLElement>(
				'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled)'
			)
		].filter((stop) => stop.tabIndex >= 0);
		const first = stops[0];
		const last = stops.at(-1);
		if (!first || !last) return;
		const at = document.activeElement;
		if (event.shiftKey && (at === first || at === heading || at === dialog)) {
			event.preventDefault();
			last.focus();
		} else if (!event.shiftKey && at === last) {
			event.preventDefault();
			first.focus();
		}
	}
</script>

<!-- A click on the dialog itself is a click on the scrim: the panel covers the rest. The
     keyboard has Escape and the close button. -->
<dialog
	bind:this={dialog}
	class="glass glass-sheet"
	aria-labelledby="{id}-title"
	onkeydown={keepFocus}
	oncancel={(event) => {
		event.preventDefault();
		onclose();
	}}
	onclose={() => {
		// The event comes late: when the sheet has been opened again meanwhile, it is about the time before.
		if (open && !dialog.open) onclose();
	}}
	onclick={(event) => {
		if (event.target === dialog) onclose();
	}}
>
	{#if open}
		<div class="panel">
			<div class="handle"></div>
			<div class="head">
				<h2 bind:this={heading} id="{id}-title" tabindex="-1">{title}</h2>
				<button type="button" class="close" aria-label={closeLabel} onclick={onclose}>
					<Icon name="close" size={20} weight={2.6} />
				</button>
			</div>
			{@render children()}
		</div>
	{/if}
</dialog>

<style>
	dialog {
		width: 100%;
		max-width: calc(var(--content-max) + 2 * var(--space-4));
		max-height: 88dvh;
		margin: auto auto 0;
		padding: 0;
		border: 0;
		border-top: 1px solid var(--edge-sheet);
		border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
		color: var(--text);
		box-shadow: var(--shadow-sheet);
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	dialog:global(.on-keyboard) {
		max-height: var(--room);
	}
	dialog[open] {
		animation: rise 0.28s cubic-bezier(0.2, 0.8, 0.2, 1);
	}
	/* Older browsers do not pass custom properties on to the backdrop. */
	dialog::backdrop {
		background: var(--scrim, rgb(0 0 0 / 0.45));
	}
	@keyframes rise {
		from {
			transform: translateY(100%);
		}
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		padding: var(--space-2) max(var(--space-4), var(--safe-right))
			calc(var(--space-3) + var(--safe-bottom)) max(var(--space-4), var(--safe-left));
	}
	.handle {
		align-self: center;
		width: 36px;
		height: 5px;
		border-radius: 3px;
		background: var(--on-glass);
		opacity: 0.45;
	}
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-3);
	}
	h2 {
		/* A long word with very large text breaks instead of pushing the close button out. */
		min-width: 0;
		overflow-wrap: anywhere;
		font-size: var(--text-title);
		font-weight: 800;
		letter-spacing: -0.01em;
	}
	.close {
		display: flex;
		align-items: center;
		justify-content: center;
		flex: none;
		width: var(--tap);
		height: var(--tap);
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: var(--card-sheet);
		color: var(--text);
		cursor: pointer;
	}
	@media (min-width: 1100px) {
		dialog {
			max-width: 30rem;
			margin: auto;
			border: 1px solid var(--edge-sheet);
			border-radius: var(--radius-sheet);
		}
		.handle {
			display: none;
		}
	}
</style>
