<script lang="ts" module>
	/** One point of a chart in words. */
	export interface Reading {
		day: string;
		value: string;
		/** Both in one phrase, for screen readers. */
		spoken: string;
	}
</script>

<script lang="ts">
	import { nearest } from './sparkline.ts';

	/**
	 * Lies over the drawing of a chart, in a box with `position: relative`: a finger, the mouse or the arrow keys choose a point. The chart
	 * shows what is chosen. For screen readers a slider, because they pass the arrow keys on to it and read the new value.
	 */
	interface Props {
		label: string;
		readings: Reading[];
		/** Where the points are, from 0 (left) to 1 (right). */
		places: number[];
		/** The chosen point. */
		at: number | null;
	}

	let { label, readings, places, at = $bindable() }: Props = $props();

	/** Below this many px a finger has not gone anywhere yet. */
	const SLOP = 6;
	/** So long (ms) a finger rests before it counts: one that only scrolls past shows nothing. */
	const REST = 100;

	let box: HTMLElement;
	/** A finger that is down and has not chosen yet. */
	let waiting: { x: number; y: number; clock: ReturnType<typeof setTimeout> } | null = null;
	let reading = false;

	const last = $derived(readings.length - 1);
	const current = $derived(at ?? last);

	function choose(x: number) {
		const { left, width } = box.getBoundingClientRect();
		at = nearest(places, (x - left) / width);
	}

	function wait(finger: typeof waiting) {
		clearTimeout(waiting?.clock);
		waiting = finger;
	}

	function read(x: number) {
		wait(null);
		reading = true;
		choose(x);
	}

	function down(event: PointerEvent) {
		if (event.pointerType === 'mouse' || !event.isPrimary) return;
		const { clientX: x, clientY: y } = event;
		reading = false;
		wait({ x, y, clock: setTimeout(() => read(x), REST) });
	}

	function move(event: PointerEvent) {
		if (event.pointerType === 'mouse') return choose(event.clientX);
		if (!event.isPrimary) return;
		if (reading) return choose(event.clientX);
		if (!waiting) return;
		const [across, along] = [
			Math.abs(event.clientX - waiting.x),
			Math.abs(event.clientY - waiting.y)
		];
		if (Math.max(across, along) < SLOP) return;
		if (across > along) read(event.clientX);
		// Up or down: the browser scrolls, and takes the finger away.
		else wait(null);
	}

	/** What was read stays when the finger is lifted: only then nothing covers it. */
	function up(event: PointerEvent) {
		if (waiting && event.isPrimary) read(event.clientX);
		reading = false;
	}

	function cancel() {
		wait(null);
		reading = false;
	}

	function key(event: KeyboardEvent) {
		if (event.altKey || event.ctrlKey || event.metaKey) return;
		if (event.key === 'Escape') {
			// The next Escape is for what is open beside the chart.
			if (at === null) return;
			at = null;
		} else if (event.key === 'ArrowLeft' || event.key === 'ArrowDown')
			at = Math.max(0, current - 1);
		else if (event.key === 'ArrowRight' || event.key === 'ArrowUp')
			at = Math.min(last, current + 1);
		else if (event.key === 'Home') at = 0;
		else if (event.key === 'End') at = last;
		else return;
		event.preventDefault();
		event.stopPropagation();
	}

	$effect(() => () => wait(null));
</script>

<svelte:window
	onpointerdown={(event) => {
		if (at !== null && !box.contains(event.target as Node)) at = null;
	}}
/>

<div
	bind:this={box}
	class="picker"
	role="slider"
	tabindex="0"
	aria-label={label}
	aria-valuemin={1}
	aria-valuemax={readings.length}
	aria-valuenow={current + 1}
	aria-valuetext={readings[current].spoken}
	onpointerdown={down}
	onpointermove={move}
	onpointerup={up}
	onpointercancel={cancel}
	onpointerleave={(event) => {
		if (event.pointerType === 'mouse') at = null;
	}}
	onfocus={() => {
		if (box.matches(':focus-visible')) at ??= last;
	}}
	onblur={() => (at = null)}
	onkeydown={key}
></div>

<style>
	.picker {
		position: absolute;
		/* A low chart is still high enough for a finger. */
		inset: min(0px, (100% - var(--tap)) / 2) 0;
		border-radius: var(--space-2);
		/* Up and down scrolls the page, across belongs to the chart. */
		touch-action: pan-y;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
		-webkit-tap-highlight-color: transparent;
	}
</style>
