<script lang="ts">
	import { onMount, tick, type Snippet } from 'svelte';
	import { currentViewport, keyboardInset, keyboardOpen, topEdge } from './keyboard.ts';

	interface Computed {
		label: string;
		value: string;
		unit?: string;
	}

	interface Props {
		/** The value calculated from what was typed. */
		main: Computed;
		/** Between the two, while there is one. */
		middle?: Computed;
		/** A second one at the end of the line. */
		side?: Computed;
		/** The save button: `light`, `large`. */
		children: Snippet;
	}

	let { main, middle, side, children }: Props = $props();

	const LOW_WINDOW = 500;
	/** The largest part of the visible window the footer may take. */
	const MOST = 0.45;

	let footer: HTMLElement;
	/** Little room (the keyboard is open, the phone lies on its side): everything stands on one line. */
	let compact = $state(false);
	/** Very large text on a small phone: a fixed footer would hide the form, so it stands at its end. */
	let loose = $state(false);

	/** The focused field never lies under the footer, and in a sheet not under its top either. */
	function reveal() {
		const field = document.activeElement;
		if (!(field instanceof HTMLElement) || footer.contains(field)) return;
		// Not for a tap on a switch or button: moving the page under the finger would lose the tap.
		if (!footer.parentElement?.contains(field) || !field.matches(':focus-visible')) return;
		const row = (field.closest('li') ?? field).getBoundingClientRect();
		const hidden = row.bottom + 8 - footer.getBoundingClientRect().top;
		// A row can be taller than the room (an open list of suggestions): the field with its label stays below the top bar.
		const label = field instanceof HTMLInputElement ? field.labels?.[0] : undefined;
		const start = Math.min(
			...[field, label ?? field].map((part) => part.getBoundingClientRect().top)
		);
		const sheet = footer.closest('dialog');
		const free = start - topEdge(footer);
		const by = Math.min(hidden, free);
		if (by > 0) (sheet ?? window).scrollBy(0, by);
		else if (free < 0) sheet?.scrollBy(0, free);
	}

	onMount(() => {
		const visual = window.visualViewport;
		const root = document.documentElement;
		let gone = false;
		let frame = 0;
		const later = () => {
			cancelAnimationFrame(frame);
			frame = requestAnimationFrame(reveal);
		};
		const follow = () => {
			const viewport = currentViewport();
			const opened = keyboardOpen(viewport) && !compact;
			compact = keyboardOpen(viewport) || viewport.visualHeight < LOW_WINDOW;
			// A sheet stands on the keyboard itself.
			footer.style.bottom = footer.closest('dialog') ? '' : `${keyboardInset(viewport)}px`;
			if (opened) later();
			void tick().then(() => {
				if (gone) return;
				loose = footer.offsetHeight > viewport.visualHeight * MOST;
				// The messages of the app stand above it (app.css), not on the save button. A sheet covers them anyway.
				if (loose || footer.closest('dialog')) root.style.removeProperty('--form-room');
				else root.style.setProperty('--form-room', `${footer.offsetHeight}px`);
			});
		};
		follow();
		// Also when the text gets larger.
		const size = new ResizeObserver(follow);
		size.observe(footer);
		visual?.addEventListener('resize', follow);
		visual?.addEventListener('scroll', follow);
		document.addEventListener('focusin', later);
		return () => {
			gone = true;
			root.style.removeProperty('--form-room');
			cancelAnimationFrame(frame);
			size.disconnect();
			visual?.removeEventListener('resize', follow);
			visual?.removeEventListener('scroll', follow);
			document.removeEventListener('focusin', later);
		};
	});
</script>

<!-- Stays at the bottom of the window, above the on-screen keyboard. The footer is sticky and
     comes last in the form, so it never covers the end of the page. -->
<div
	bind:this={footer}
	class={['glass glass-footer footer', compact && 'compact', loose && 'loose']}
>
	<div class="inner">
		<div class={['values', { three: middle !== undefined }]} role="status">
			<div>
				<span class="label">{main.label}</span>
				<span class="number total">
					{main.value}
					{#if main.unit}<span class="unit">{main.unit}</span>{/if}
				</span>
			</div>
			{#if middle}
				<div class="middle">
					<span class="label">{middle.label}</span>
					<span class="number second">
						{middle.value}
						{#if middle.unit}<span class="unit">{middle.unit}</span>{/if}
					</span>
				</div>
			{/if}
			{#if side}
				<div class="side">
					<span class="label">{side.label}</span>
					<span class="number second">
						{side.value}
						{#if side.unit}<span class="unit">{side.unit}</span>{/if}
					</span>
				</div>
			{/if}
		</div>
		<div class="buttons">{@render children()}</div>
	</div>
</div>

<style>
	.footer {
		--focus: var(--on-hero);
		position: sticky;
		bottom: 0;
		z-index: 5;
		/* Out of the page's side padding, to the window's edges on a phone. */
		margin: var(--space-5) calc(-1 * max(var(--space-4), var(--safe-right)))
			calc(-1 * (var(--space-6) + max(var(--nav-bottom), var(--safe-bottom))))
			calc(-1 * max(var(--space-4), var(--safe-left)));
		padding: var(--space-4) max(1.25rem, var(--safe-right)) max(var(--space-4), var(--safe-bottom))
			max(1.25rem, var(--safe-left));
		border-top: 1px solid var(--edge-footer);
		border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
		color: var(--on-hero);
		box-shadow: var(--shadow-footer);
	}
	.inner {
		display: flex;
		flex-direction: column;
		gap: 0.875rem;
	}
	.loose {
		position: static;
	}
	.buttons {
		display: flex;
		gap: var(--space-3);
	}
	.buttons > :global(button) {
		padding-inline: var(--space-3);
	}
	/* "Cancel" beside the save button. */
	.buttons > :global(button:not(:only-child, :last-child)) {
		flex: none;
		width: auto;
		padding-inline: var(--space-4);
	}
	/* With the keyboard: one line, the values small next to the button. */
	.compact {
		padding-block: var(--space-2);
	}
	.compact .inner {
		flex-direction: row;
		align-items: center;
		gap: var(--space-3);
	}
	.compact .values {
		flex: 1 1 0;
		min-width: 0;
		flex-wrap: nowrap;
		overflow: hidden;
	}
	.compact .side {
		text-align: start;
		margin-inline-start: 0;
	}
	.compact .label {
		font-size: var(--text-caption);
		white-space: nowrap;
	}
	.compact .number {
		font-size: var(--text-body);
		white-space: nowrap;
	}
	.compact .unit {
		font-size: var(--text-caption);
	}
	.compact .buttons {
		flex: 0 1 auto;
	}
	.compact .buttons > :global(button) {
		flex: 0 1 auto;
		width: auto;
		min-height: var(--tap);
	}
	.values {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 0 var(--space-4);
	}
	.values > div {
		display: flex;
		flex-direction: column;
	}
	.side {
		margin-inline-start: auto;
		text-align: end;
	}
	.label {
		font-size: var(--text-footnote);
		font-weight: 700;
		color: var(--on-hero-secondary);
	}
	.total {
		font-size: var(--number-total);
		line-height: 1.1;
	}
	.second {
		font-size: var(--text-title);
		line-height: 1.3;
	}
	.unit {
		font-family: var(--font);
		font-size: var(--text-callout);
		font-weight: 700;
		letter-spacing: 0;
		color: var(--on-hero-secondary);
	}
	/* With a third value in between all three stand on one line, also on a narrow phone, and so do their labels. */
	.three {
		align-items: flex-start;
		gap: 0 var(--space-3);
	}
	.three .total {
		font-size: min(1.625rem, 7vw);
		line-height: 1.2;
	}
	.three .second {
		font-size: min(1.25rem, 5.4vw);
	}
	.three .unit {
		font-size: var(--text-caption);
	}
	/* Beside the button on the keyboard there is room for two. */
	.compact .middle {
		display: none;
	}
	:global(dialog) .footer {
		margin-bottom: calc(-1 * (var(--space-3) + var(--safe-bottom)));
	}
	/* In a sheet of the desktop: a card at its lower edge, and the values next to each other from the start. */
	@media (min-width: 1100px) {
		:global(dialog) .footer {
			bottom: 0.625rem;
			margin: auto -0.75rem -0.625rem;
			padding: 0.875rem 1rem 1rem;
			border: 1px solid var(--edge-footer);
			border-radius: 1.375rem;
		}
		/* What scrolls by does not come out again below the card. */
		:global(dialog) .footer::after {
			content: '';
			position: absolute;
			inset: calc(100% + 1px) 0 auto;
			height: 0.625rem;
			background: var(--glass-sheet-solid);
		}
		:global(dialog) .values {
			justify-content: flex-start;
			gap: 0 0.875rem;
		}
		:global(dialog) .side {
			margin-inline-start: 0;
			text-align: start;
		}
		:global(dialog) .values > div + div {
			padding-inline-start: 0.875rem;
			border-inline-start: 1px solid var(--hero-divider);
		}
		:global(dialog) .values .number {
			font-size: 1.1875rem;
			line-height: 1.4;
			white-space: nowrap;
		}
		:global(dialog) .values .side .number {
			font-size: 1.375rem;
			line-height: 1.2;
		}
		:global(dialog) .unit {
			font-size: var(--text-caption);
		}
	}
</style>
