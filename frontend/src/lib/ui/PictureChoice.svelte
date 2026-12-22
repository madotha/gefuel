<script lang="ts">
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';

	interface Props {
		/** Accessible name of the group. */
		label: string;
		options: { value: string; label: string; icon: IconName }[];
		value: string;
		/** A tap, Enter or Space on a tile, also on the chosen one. */
		onpick: (value: string) => void;
	}

	let { label, options, value, onpick }: Props = $props();

	let group: HTMLElement;
	const tiles = () => [...group.querySelectorAll<HTMLElement>('[role="radio"]')];
	// The tile the Tab key leads to: the chosen one, then wherever the arrow keys went.
	let current = $derived(
		Math.max(
			0,
			options.findIndex((option) => option.value === value)
		)
	);

	/**
	 * The chosen tile is in view when its sheet opens, also in a low window. Safari drops or shifts a scroll position that
	 * is set while the sheet slides in (0.28 s, later on a slow phone), so it is looked after for a second, unless the
	 * user has touched the sheet by then.
	 */
	function reveal(element: HTMLElement) {
		const sheet = element.closest('dialog');
		if (!sheet) return;
		const show = () => {
			const chosen = element.querySelector<HTMLElement>('[aria-checked="true"]');
			if (!chosen) return;
			// Distances in the layout, not on the screen: the sheet is still sliding in.
			let bottom = chosen.offsetHeight;
			for (let part: Element | null = chosen; part instanceof HTMLElement && part !== sheet;) {
				bottom += part.offsetTop;
				part = part.offsetParent;
			}
			const wanted = bottom + 8 - sheet.clientHeight;
			if (wanted > sheet.scrollTop) sheet.scrollTop = wanted;
		};
		const frame = requestAnimationFrame(show);
		const again = [300, 600, 1000].map((ms) => setTimeout(show, ms));
		const stop = () => again.forEach(clearTimeout);
		const touches = ['pointerdown', 'wheel', 'keydown'] as const;
		for (const touch of touches) sheet.addEventListener(touch, stop, { passive: true });
		return () => {
			cancelAnimationFrame(frame);
			stop();
			for (const touch of touches) sheet.removeEventListener(touch, stop);
		};
	}

	/** Arrows only move: a choice closes the sheet, so it takes Enter or Space. */
	function move(event: KeyboardEvent) {
		const columns = getComputedStyle(group).gridTemplateColumns.split(' ').length;
		const last = options.length - 1;
		const target = {
			ArrowRight: current === last ? 0 : current + 1,
			ArrowLeft: current === 0 ? last : current - 1,
			ArrowDown: current + columns,
			ArrowUp: current - columns,
			Home: 0,
			End: last
		}[event.key];
		if (target === undefined) return;
		event.preventDefault();
		if (target < 0 || target > last) return;
		current = target;
		tiles()[target]?.focus();
	}
</script>

<div
	bind:this={group}
	class="group"
	role="radiogroup"
	aria-label={label}
	tabindex="-1"
	onkeydown={move}
	{@attach reveal}
>
	{#each options as option, index (option.value)}
		<button
			type="button"
			role="radio"
			class={option.value === value ? 'hero' : 'card'}
			aria-checked={option.value === value}
			tabindex={index === current ? 0 : -1}
			onclick={() => onpick(option.value)}
		>
			<Icon name={option.icon} size={36} />
			<span>{option.label}</span>
			{#if option.value === value}
				<span class="mark"><Icon name="check" size={16} weight={3} /></span>
			{/if}
		</button>
	{/each}
</div>

<style>
	/* Three columns; fewer when a word would not fit (very large text). */
	.group {
		--gap: var(--space-2);
		display: grid;
		grid-template-columns: repeat(
			auto-fit,
			minmax(max(5.5rem, calc((100% - 2 * var(--gap)) / 3 - 0.5px)), 1fr)
		);
		gap: var(--gap);
	}
	button {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.375rem;
		min-width: 0;
		min-height: 5.25rem;
		padding: 0.625rem var(--space-1) var(--space-2);
		border: 1px solid transparent;
		border-radius: var(--radius-button);
		font-size: var(--text-footnote);
		font-weight: 600;
		line-height: 1.2;
		text-align: center;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}
	button > span:not(.mark) {
		max-width: 100%;
		overflow-wrap: anywhere;
		hyphens: auto;
	}
	.card {
		background: var(--card-sheet);
		color: var(--text);
	}
	.card :global(svg) {
		color: var(--accent-text);
	}
	/* The chosen one: also bold and with a check mark, not by its colour alone. */
	.hero {
		border-color: var(--hero-edge);
		font-weight: 700;
	}
	.hero:focus-visible {
		outline-offset: -6px;
	}
	.mark {
		position: absolute;
		top: 0.375rem;
		inset-inline-end: 0.375rem;
		display: flex;
	}
	button:active {
		opacity: 0.7;
	}
</style>
