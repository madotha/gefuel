<script lang="ts" module>
	import { OneOpen } from '#lib/motion/index.ts';

	export interface SwipeAction {
		/** The button's text. */
		label: string;
		/** Asked at the first touch. */
		enabled: () => boolean;
		run: () => void;
	}

	const only = new OneOpen();
</script>

<script lang="ts">
	import { flushSync, onDestroy, type Snippet } from 'svelte';
	import {
		amount,
		feel,
		move,
		staysOpen,
		swallowClick,
		swipeable,
		whereIs
	} from '#lib/motion/index.ts';
	import Icon from './Icon.svelte';

	/**
	 * A row that is swiped from right to left to uncover a button, which alone does something. An extra for the finger: covered, the button
	 * is not there at all, so the row needs another way to the same action.
	 */
	interface Props {
		action: SwipeAction;
		children: Snippet;
	}

	let { action, children }: Props = $props();

	let row = $state<HTMLElement>();
	let front = $state<HTMLElement>();
	let button = $state<HTMLButtonElement>();
	/** Something of the button is to be seen. */
	let shown = $state(false);
	let open = $state(false);

	const shift = (offset: number) => (offset === 0 ? '' : `translateX(${-offset}px)`);

	/** From where it is now to its place. */
	async function settle(to: number) {
		if (!front) return;
		const { x } = whereIs(front);
		front.style.transform = shift(to);
		const frames = [
			{ transform: `translateX(${x}px)` },
			{ transform: to === 0 ? 'none' : shift(to) }
		];
		if ((await move(front, frames, feel('swipe'))) && to === 0 && !open) shown = false;
	}

	function close() {
		only.closed(close);
		open = false;
		void settle(0);
	}

	onDestroy(() => only.closed(close));

	const attach = (element: HTMLElement) =>
		swipeable(element, {
			enabled: () => open || action.enabled(),
			take: () => {
				flushSync(() => (shown = true));
				only.opened(close);
				const { x } = whereIs(element);
				void move(element, [], null);
				return { offset: Math.max(0, -x), size: button?.offsetWidth ?? 0 };
			},
			move: (offset) => (element.style.transform = shift(offset)),
			release: (offset, speed) => {
				const size = button?.offsetWidth ?? 0;
				const limits = { far: amount('swipe-far'), fast: amount('swipe-fast') };
				if (speed === null || !staysOpen(offset, size, speed, limits)) return close();
				open = true;
				void settle(size);
			},
			tap: () => {
				if (!open) return false;
				close();
				return true;
			}
		});

	// A tap elsewhere closes it and does nothing else; so do scrolling and Escape.
	$effect(() => {
		if (!open) return;
		const outside = (event: PointerEvent) => {
			if (event.target instanceof Node && row?.contains(event.target)) return;
			swallowClick();
			close();
		};
		const escape = (event: KeyboardEvent) => {
			if (event.key !== 'Escape' || event.defaultPrevented) return;
			event.preventDefault();
			close();
		};
		addEventListener('pointerdown', outside, { capture: true });
		addEventListener('scroll', close, { passive: true });
		addEventListener('keydown', escape);
		return () => {
			removeEventListener('pointerdown', outside, { capture: true });
			removeEventListener('scroll', close);
			removeEventListener('keydown', escape);
		};
	});
</script>

<div class="row" bind:this={row}>
	{#if shown}
		<button
			type="button"
			bind:this={button}
			onclick={() => {
				close();
				action.run();
			}}
		>
			<Icon name="trash" size={20} weight={2.2} />
			<span>{action.label}</span>
		</button>
	{/if}
	<div class={['front', { over: shown }]} bind:this={front} {@attach attach}>
		{@render children()}
	</div>
</div>

<style>
	.row {
		position: relative;
	}
	.front {
		position: relative;
		/* The browser scrolls up and down; across is for the swipe. */
		touch-action: pan-y pinch-zoom;
	}
	/* The card shows a little of the page through; nothing of the button. */
	.over {
		background: var(--surface);
	}
	button {
		position: absolute;
		inset: 0 0 0 auto;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.125rem;
		min-width: 5.5rem;
		max-width: 60%;
		padding: 0 var(--space-3);
		border: 0;
		background: var(--danger-fill);
		color: var(--on-danger);
		font-size: var(--text-callout);
		font-weight: 700;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	button:focus-visible {
		outline-color: var(--on-danger);
		outline-offset: -4px;
	}
</style>
