<script lang="ts">
	import { drawIn, fadeIn } from '#lib/motion/index.ts';
	import ChartNote from './ChartNote.svelte';
	import ChartPicker, { type Reading } from './ChartPicker.svelte';
	import Icon from './Icon.svelte';
	import type { IconName } from './icons.ts';
	import { sparkline } from './sparkline.ts';

	interface Props {
		icon: IconName;
		label: string;
		/** What the line shows, e.g. "last 6 stops". */
		note: string;
		/** Oldest first. */
		values: number[];
		/** The same in words, for the one that is touched. */
		readings: Reading[];
		/** The same in words, for screen readers: from, to, unit. */
		description: string;
		/**
		 * The history behind the line. Only the title line is the link: a finger on the line itself reads a price. The caller passes a
		 * resolved address.
		 */
		href?: string;
	}

	let { icon, label, note, values, readings, description, href }: Props = $props();

	const width = 326;
	const height = 46;
	const points = $derived(sparkline(values, width, height, 6));
	const line = $derived(points.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(' '));
	const last = $derived(points.at(-1));
	let chosen = $state<number | null>(null);
	/** There may be fewer points after a refresh. */
	const at = $derived(chosen !== null && chosen < points.length ? chosen : null);
	const touched = $derived(at === null ? undefined : points[at]);
	const dot = $derived(touched ?? last);
</script>

<div class="card tile">
	<span class="top">
		{#if href !== undefined}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
			<a class="label link" {href}>
				<Icon name={icon} size={16} />{label}
				<span class="chevron"><Icon name="right" size={12} weight={2.8} /></span>
			</a>
		{:else}
			<span class="label"><Icon name={icon} size={16} />{label}</span>
		{/if}
		<span class="note"><ChartNote {note} {readings} {at} /></span>
	</span>
	<div class="drawing">
		<svg role="img" aria-label={description} viewBox="0 0 {width} {height}">
			{#if touched}<line x1={touched.x} x2={touched.x} y1="0" y2={height} />{/if}
			{#if last && dot}
				<polygon points="{points[0].x},{height} {line} {last.x},{height}" {@attach fadeIn} />
				<polyline points={line} pathLength="1" {@attach drawIn} />
				<circle cx={dot.x} cy={dot.y} r={touched ? 6 : 4.5} {@attach fadeIn} />
			{/if}
		</svg>
		{#if points.length > 0}
			<ChartPicker
				{label}
				{readings}
				places={points.map(({ x }) => x / width)}
				bind:at={() => at, (next) => (chosen = next)}
			/>
		{/if}
	</div>
</div>

<style>
	.tile {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: 0.875rem var(--space-4) var(--space-3);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0 var(--space-3);
		font-size: var(--text-footnote);
	}
	.label {
		display: flex;
		align-items: center;
		gap: 0.375rem;
		font-weight: 600;
		color: var(--accent-text);
	}
	/* 44 px to touch, without taking more room: what it has above the line of text lies over the padding of the card, the rest over the gap. */
	.link {
		min-height: 2.75rem;
		margin-block: calc((1lh - 2.75rem) / 2);
		color: var(--accent-text);
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	.chevron {
		display: flex;
	}
	.note {
		color: var(--text-secondary);
	}
	.drawing {
		position: relative;
	}
	svg {
		display: block;
		width: 100%;
	}
	line {
		stroke: var(--accent);
		stroke-width: 1.5;
		opacity: 0.6;
	}
	polygon {
		fill: var(--tint);
	}
	polyline {
		fill: none;
		stroke: var(--accent);
		stroke-width: 2.5;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	circle {
		fill: var(--accent);
		stroke: var(--surface);
		stroke-width: 2;
	}
</style>
