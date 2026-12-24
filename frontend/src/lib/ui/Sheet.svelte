<script lang="ts">
	import { untrack, type Snippet } from 'svelte';
	import {
		amount,
		closes,
		feel,
		halt,
		leave,
		move,
		pullable,
		settlePages,
		takeOver,
		time,
		whereIs
	} from '#lib/motion/index.ts';
	import { desktop } from './desktop.svelte.ts';
	import Icon from './Icon.svelte';
	import { currentViewport, keyboardInset, keyboardOpen } from './keyboard.ts';
	import { roomChanged } from './room.ts';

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
		/**
		 * On the desktop the sheet stands beside the page, which stays usable: for something opened from a list. Escape closes it
		 * from anywhere. Below 1100 px it is a modal sheet like every other.
		 */
		beside?: boolean;
		/** Beside the page, and over another sheet there: that one stays as it is and comes back when this one closes. */
		over?: boolean;
		/**
		 * From the bottom it reaches almost to the top edge, for a form: what closes it (then named in words) and `tools` stay at its top
		 * while the content scrolls. At its very top a finger pulls it down anywhere; further down the same way scrolls.
		 */
		tall?: boolean;
		/** What gets the focus on opening instead of the title: a field to type in, which keeps an open keyboard open. */
		start?: () => HTMLElement | null | undefined;
		/** Before the title, e.g. an avatar. */
		lead?: Snippet;
		/** A small line below the title. */
		note?: string;
		/** Before the close button, e.g. arrows to the next and previous entry. */
		tools?: Snippet;
		children: Snippet;
	}

	let {
		open,
		title,
		closeLabel,
		onclose,
		returnFocus = null,
		beside = false,
		over = false,
		tall = false,
		start,
		lead,
		note,
		tools,
		children
	}: Props = $props();

	const id = $props.id();
	let dialog: HTMLDialogElement;
	let heading = $state<HTMLElement>();

	const modal = $derived(!(beside && desktop.current));
	/** How it was opened: a window that gets narrower or wider changes that. */
	let openedModal = true;

	/** For the caller: something else is shown in the open sheet, and a screen reader starts at its title again. */
	export function focusTitle(): void {
		heading?.focus();
	}

	// ---- Movement: from the bottom on the phone, from the right edge on the desktop ----

	type Side = 'bottom' | 'right';
	const sideNow = (): Side => (desktop.current ? 'right' : 'bottom');
	/** Null: it is closed. */
	let side: Side | null = null;
	let scrolled = 0;
	/** The content goes on under the top of a tall one. */
	let under = $state(false);
	let veil: Animation | null = null;

	const shift = (at: Side, px: number | string) =>
		`translate${at === 'right' ? 'X' : 'Y'}(${typeof px === 'number' ? `${px}px` : px})`;

	/** The scrim while the sheet is on its way. Not every browser can move it: there it is just there. */
	function fadeScrim(from: number) {
		veil?.cancel();
		const come = feel('in');
		if (!openedModal || !come) return;
		try {
			veil = dialog.animate([{ opacity: from }, { opacity: 1 }], {
				...come,
				pseudoElement: '::backdrop'
			});
		} catch {
			veil = null;
		}
	}
	function scrimNow(): number {
		if (!openedModal) return 0;
		const opacity = Number.parseFloat(getComputedStyle(dialog, '::backdrop').opacity);
		return Number.isNaN(opacity) ? 1 : opacity;
	}

	/** To its place, from `px` below it or beside it. */
	function slideIn(at: Side, px: number, scrim: number) {
		dialog.style.transform = '';
		dialog.style.removeProperty('--veil');
		dialog.setAttribute('data-moving', '');
		fadeScrim(scrim);
		void move(dialog, [{ transform: shift(at, px) }, { transform: 'none' }], feel('in')).then(
			(ended) => {
				if (ended) dialog?.removeAttribute('data-moving');
			}
		);
	}

	function arrive() {
		const at = sideNow();
		side = at;
		scrolled = 0;
		under = false;
		// Opened while the last one is on its way out: it comes back from there.
		const last = takeOver(at);
		const size = at === 'right' ? dialog.offsetWidth : dialog.offsetHeight;
		const seen = last ? (at === 'right' ? last.width - last.x : last.height - last.y) : 0;
		slideIn(at, Math.max(0, size - seen), last?.veil ?? 0);
	}

	/** The dialog is closed at once; what slides out is a picture of it. `there`: it is still in the page. */
	function depart(element: HTMLDialogElement, there: boolean) {
		const at = side;
		side = null;
		// The window has changed its layout: the content stands elsewhere now.
		if (at === null || at !== sideNow()) return;
		const place = there ? whereIs(element) : { x: 0, y: 0 };
		const from = at === 'right' ? place.x : place.y;
		element.setAttribute('data-moving', '');
		leave(element, {
			kind: at,
			scroll: scrolled,
			frames: [{ transform: shift(at, from) }, { transform: shift(at, '100%') }],
			veil: openedModal ? { background: 'var(--scrim)', from: there ? scrimNow() : 1 } : undefined
		});
	}

	// Before its content is taken out of the page.
	$effect.pre(() => {
		if (!open && dialog?.open) untrack(() => depart(dialog, true));
	});
	// Taken out as a whole, e.g. with the page of a fuel stop.
	$effect(() => {
		const element = dialog;
		return () => {
			clearTimeout(asked);
			halt(element);
			if (side !== null && element.open) depart(element, false);
			if (element.classList.contains('beside')) roomChanged();
		};
	});

	// ---- Pulled down, only from the bottom ----

	let asked: ReturnType<typeof setTimeout> | undefined;

	function springBack() {
		const { y } = whereIs(dialog);
		slideIn('bottom', y, scrimNow());
	}

	/** Is the finger on something that can be pulled? In a tall sheet: only where nothing can be scrolled back. */
	function pulls({ target, pointerType }: PointerEvent): boolean {
		// A question over the form stands inside it, and is pulled away alone.
		if (!(target instanceof Element) || target.closest('dialog') !== dialog) return false;
		// A mouse marks text; and a tap that was not quite still has to save.
		if (pointerType !== 'touch' && !target.closest('.top')) return false;
		if (target.closest('[type="submit"]')) return false;
		for (let part: Element | null = target; part; part = part.parentElement) {
			if (part.scrollTop > 0) return false;
			if (part === dialog) break;
		}
		return true;
	}

	const pull = (handle: HTMLElement) =>
		pullable(handle, {
			enabled: (event) => side === 'bottom' && sideNow() === 'bottom' && (!tall || pulls(event)),
			scrolls: tall,
			take: () => {
				clearTimeout(asked);
				const { y } = whereIs(dialog);
				halt(dialog);
				veil?.cancel();
				dialog.setAttribute('data-moving', '');
				return y;
			},
			move: (offset) => {
				if (!open) return;
				dialog.style.transform = shift('bottom', offset);
				dialog.style.setProperty(
					'--veil',
					String(Math.min(1, Math.max(0, 1 - offset / dialog.offsetHeight)))
				);
			},
			release: (offset, speed) => {
				if (!open) return;
				const limits = { far: amount('pull-far'), fast: amount('pull-fast') };
				if (speed === null || !closes(offset, dialog.offsetHeight, speed, limits)) {
					springBack();
					return;
				}
				// The caller closes it, or asks first, or cannot now: then it goes back into place.
				asked = setTimeout(() => {
					if (open) springBack();
				}, time('pull-wait'));
				onclose();
			}
		});

	// A native dialog. Modal: the page behind it is inert and it lies above everything else.
	$effect(() => {
		if (open && (!dialog.open || openedModal !== modal)) {
			const wasOpen = dialog.open;
			const inside = wasOpen ? document.activeElement : null;
			if (dialog.open) dialog.close();
			openedModal = modal;
			// The browser then puts the focus there itself: with a step in between iOS would close the keyboard.
			const first = wasOpen ? null : start?.();
			first?.setAttribute('autofocus', '');
			if (modal) dialog.showModal();
			else {
				// It is fixed to the window, which a page on its way would not let it be.
				settlePages();
				dialog.show();
			}
			// On the title, not on the first button: a screen reader starts at the top, and a
			// tap on a phone shows no focus ring. After a change of the window it stays where it was.
			if (inside instanceof HTMLElement && dialog.contains(inside)) inside.focus();
			else (first ?? heading)?.focus({ preventScroll: true });
			if (wasOpen) side = sideNow();
			else untrack(arrive);
			roomChanged();
		} else if (!open && dialog.open) {
			// Beside the page the user may have gone on there: the focus is not taken away.
			const elsewhere =
				!openedModal &&
				document.activeElement !== document.body &&
				!dialog.contains(document.activeElement);
			dialog.close();
			clearTimeout(asked);
			halt(dialog);
			dialog.removeAttribute('data-moving');
			dialog.style.transform = '';
			dialog.style.removeProperty('--veil');
			roomChanged();
			if (!elsewhere) returnFocus?.focus();
		}
	});

	/** A dialog that is not modal has no Escape of its own. */
	function escape(event: KeyboardEvent) {
		if (event.key !== 'Escape' || !open || modal || event.defaultPrevented) return;
		// A question that lies above it closes first, and so does another sheet.
		if (document.querySelector('dialog[open]:not(.beside)')) return;
		if (!over && document.querySelector('dialog.over[open]')) return;
		event.preventDefault();
		onclose();
	}

	// The sheet stands on the on-screen keyboard, in the part of the window that is left. `--room`: its largest height,
	// for a long list inside that scrolls by itself. iOS may have moved the window up by the whole keyboard: then there is
	// nothing to stand on, but still only this part to be seen.
	$effect(() => {
		if (!open) return;
		const visual = window.visualViewport;
		const follow = () => {
			const viewport = currentViewport();
			const inset = keyboardInset(viewport);
			const typing = keyboardOpen(viewport);
			const share = desktop.current ? 1 : 0.88;
			const room = typing ? viewport.visualHeight - 8 : viewport.visualHeight * share;
			dialog.style.setProperty('--room', `${room}px`);
			dialog.style.marginBottom = inset > 0 ? `${inset}px` : '';
			dialog.classList.toggle('on-keyboard', typing);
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
		if (event.key !== 'Tab' || !modal) return;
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

<svelte:window onkeydown={escape} />

{#snippet names()}
	<div class="names">
		<h2 bind:this={heading} id="{id}-title" tabindex="-1">{title}</h2>
		{#if note}<p class="note">{note}</p>{/if}
	</div>
{/snippet}

<!-- A click on the dialog itself is a click on the scrim: the panel covers the rest. The
     keyboard has Escape and the close button. -->
<dialog
	bind:this={dialog}
	class={['glass glass-sheet', { beside: !modal, over: over && !modal, tall }]}
	aria-labelledby="{id}-title"
	onkeydown={keepFocus}
	onscroll={() => {
		scrolled = dialog.scrollTop;
		under = scrolled > 0;
	}}
	oncancel={(event) => {
		event.preventDefault();
		onclose();
	}}
	onclose={() => {
		// The event comes late: when the sheet has been opened again meanwhile, it is about the time before.
		if (open && !dialog.open) onclose();
	}}
	onclick={(event) => {
		if (modal && event.target === dialog) onclose();
	}}
>
	{#if open}
		<div class="panel" {@attach tall ? pull : undefined}>
			<div class={['top', { under }]} {@attach tall ? undefined : pull}>
				<div class="handle"></div>
				<div class="head">
					{#if tall && !desktop.current}
						<button type="button" class="cancel" onclick={onclose}>
							<Icon name="close" size={20} weight={2.6} />
							<span>{closeLabel}</span>
						</button>
						{@render tools?.()}
					{:else}
						{@render lead?.()}
						{@render names()}
						{@render tools?.()}
						<button
							type="button"
							class="close give round"
							aria-label={closeLabel}
							onclick={onclose}
						>
							<Icon name="close" size={20} weight={2.6} />
						</button>
					{/if}
				</div>
			</div>
			{#if tall && !desktop.current}{@render names()}{/if}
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
	/* No blur on the way: solid, and with something below its lower edge when it is pulled up. */
	dialog:global([data-moving]) {
		background: var(--glass-sheet-solid);
		-webkit-backdrop-filter: none;
		backdrop-filter: none;
		box-shadow:
			var(--shadow-sheet),
			0 1.5rem 0 var(--glass-sheet-solid);
		will-change: transform;
	}
	/* Older browsers do not pass custom properties on to the backdrop. */
	dialog::backdrop {
		background: var(--scrim, rgb(0 0 0 / 0.45));
		opacity: var(--veil, 1);
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
		padding: var(--space-2) max(var(--space-4), var(--safe-right))
			calc(var(--space-3) + var(--safe-bottom)) max(var(--space-4), var(--safe-left));
	}
	.top {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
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
	.names {
		flex: 1;
		min-width: 0;
	}
	.note {
		font-size: var(--text-footnote);
		color: var(--text-secondary);
		overflow-wrap: anywhere;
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
	/* On the desktop its place is the right edge, over the whole height. */
	@media (min-width: 1100px) {
		dialog {
			width: var(--sheet-width);
			max-width: none;
			height: 100dvh;
			max-height: none;
			margin: 0 0 0 auto;
			border-top: 0;
			border-inline-start: 1px solid var(--edge-sheet);
			border-radius: 0;
			box-shadow: var(--shadow-side);
		}
		dialog.beside {
			position: fixed;
			inset: 0 0 0 auto;
			z-index: 11;
		}
		dialog.over {
			z-index: 12;
		}
		/* Under it nothing can be reached, and nothing is lost. */
		:global(:root:has(dialog.over[open])) dialog.beside:not(.over) {
			visibility: hidden;
			/* Only when the other one stands. */
			transition: visibility 0s var(--motion-in-time);
		}
		dialog:global([data-moving]) {
			box-shadow: var(--shadow-side);
		}
		/* The whole height, so a click below the content is not one on the scrim. */
		.panel {
			min-height: 100%;
			padding: 1.25rem 1.375rem;
		}
		.handle {
			display: none;
		}
	}
	/* Here the finger pulls the sheet, it does not scroll. */
	@media (max-width: 1099.98px) {
		.top {
			touch-action: none;
			-webkit-user-select: none;
			user-select: none;
			/* Also what is above the grabber and beside the title. */
			margin: calc(-1 * var(--space-2)) calc(-1 * var(--space-4)) 0;
			padding: var(--space-2) var(--space-4) 0;
		}
		.tall {
			/* What is behind it stays in sight. */
			height: calc(100dvh - var(--safe-top) - 32px);
			max-height: none;
			/* Solid: numbers are typed here, with a whole page behind it, and it scrolls. */
			background: var(--glass-sheet-solid);
			-webkit-backdrop-filter: none;
			backdrop-filter: none;
			/* Nothing gives at its ends: there the finger pulls. */
			overscroll-behavior: none;
			/* What gets the focus stands clear of its top and of a form's footer. */
			scroll-padding-block: calc(var(--tap) + 2rem) 7rem;
		}
		.tall:global(.on-keyboard) {
			height: calc(var(--room) - var(--safe-top));
			max-height: none;
		}
		.tall .panel {
			min-height: 100%;
			padding-top: 0;
		}
		.tall .names {
			flex: none;
		}
		.tall .top {
			position: sticky;
			top: 0;
			z-index: 6;
			gap: var(--space-2);
			margin: 0 calc(-1 * max(var(--space-4), var(--safe-right))) 0
				calc(-1 * max(var(--space-4), var(--safe-left)));
			padding: var(--space-2) max(var(--space-4), var(--safe-right)) var(--space-2)
				max(var(--space-4), var(--safe-left));
			border-bottom: 1px solid transparent;
			background: var(--glass-sheet-solid);
			touch-action: pan-y;
		}
		.tall .under {
			border-bottom-color: var(--separator);
		}
		.tall .head {
			container-type: inline-size;
		}
		.cancel {
			display: inline-flex;
			align-items: center;
			justify-content: center;
			flex: none;
			min-height: var(--tap);
			padding: 0 var(--space-4);
			border: 0;
			border-radius: var(--radius-pill);
			background: var(--tint);
			color: var(--accent-text);
			font-weight: 700;
			cursor: pointer;
		}
		.cancel:active {
			opacity: 0.7;
		}
		.cancel :global(svg) {
			display: none;
		}
		/* Very large text on a narrow phone: the cross alone, as in the bar of a page (TopBar.svelte). */
		@container (max-width: 15rem) {
			.cancel {
				width: var(--tap);
				padding: 0;
			}
			.cancel :global(svg) {
				display: block;
			}
			.cancel span {
				position: absolute;
				width: 1px;
				height: 1px;
				overflow: hidden;
				clip-path: inset(50%);
			}
			.cancel ~ :global(button > svg:first-child) {
				display: none;
			}
		}
	}
</style>
