<script lang="ts">
	import { drawIn, fadeIn } from '#lib/motion/index.ts';
	import ChartNote from './ChartNote.svelte';
	import ChartPicker, { type Reading } from './ChartPicker.svelte';
	import Icon from './Icon.svelte';
	import { labelled } from './sparkline.ts';

	interface Props {
		label: string;
		/** What the line shows, e.g. "last 6 stops". */
		note: string;
		/** Oldest first, each with the day below it. */
		points: { value: number; day: string }[];
		/** The same points in words, for the one that is touched. */
		readings: Reading[];
		/** The newest value, formatted: written next to its point. */
		latest: string;
		/** The same in words, for screen readers. */
		description: string;
		/** The history behind the line; only the title is the link. The caller passes a resolved address. */
		href?: string;
	}

	let { label, note, points, readings, latest, description, href }: Props = $props();

	const HEIGHT = 130;
	const PAD = 12;
	/** For the newest value, above or below its point. */
	const ROOM = 16;
	/** Drawn in real pixels, so lines and points keep their size whatever the window has. */
	let width = $state(0);
	const drawn = $derived(
		labelled(
			points.map(({ value }) => value),
			width,
			HEIGHT,
			PAD,
			ROOM
		)
	);
	const line = $derived(
		width === 0
			? []
			: drawn.points.map(({ y }, index) => ({
					// In the middle of the column of its day.
					x: ((index + 0.5) * width) / points.length,
					y
				}))
	);
	const path = $derived(line.map(({ x, y }) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' '));
	const last = $derived(line.at(-1));
	let chosen = $state<number | null>(null);
	/** There may be fewer points after a refresh. */
	const at = $derived(chosen !== null && chosen < line.length ? chosen : null);
	const touched = $derived(at === null ? undefined : line[at]);
</script>

<!-- On the teal card only: white on the accent surface. -->
<div class="chart">
	<div class="top">
		{#if href !== undefined}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the caller resolves it -->
			<a class="label link" {href}>{label}<Icon name="right" size={12} weight={2.8} /></a>
		{:else}
			<span class="label">{label}</span>
		{/if}
		<span class="note"><ChartNote {note} {readings} {at} /></span>
	</div>
	<div class="drawing" bind:clientWidth={width}>
		<svg role="img" aria-label={description} {width} height={HEIGHT}>
			{#each [1, HEIGHT / 2, HEIGHT - 1] as y (y)}
				<line x1="0" x2={width} y1={y} y2={y} />
			{/each}
			{#if touched}<line class="guide" x1={touched.x} x2={touched.x} y1="0" y2={HEIGHT} />{/if}
			{#if last}
				<polygon points="{line[0].x},{HEIGHT} {path} {last.x},{HEIGHT}" {@attach fadeIn} />
				<polyline points={path} pathLength="1" {@attach drawIn} />
				<g {@attach fadeIn}>
					{#each line as { x, y } (x)}<circle cx={x} cy={y} r={touched?.x === x ? 7 : 4} />{/each}
					<!-- Where the line does not come from. -->
					<text x={last.x} y={drawn.below ? last.y + 22 : last.y - 12} text-anchor="middle">
						{latest}
					</text>
				</g>
			{/if}
		</svg>
		{#if line.length > 0}
			<ChartPicker
				{label}
				{readings}
				places={line.map(({ x }) => x / width)}
				bind:at={() => at, (next) => (chosen = next)}
			/>
		{/if}
	</div>
	<div class="days" aria-hidden="true">
		{#each points as { day }, index (index)}<span>{day}</span>{/each}
	</div>
</div>

<style>
	.chart {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		min-width: 0;
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: 0 var(--space-3);
	}
	.label {
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.link {
		display: inline-flex;
		align-items: center;
		gap: 0.375rem;
		min-height: 2.75rem;
		/* 44 px to touch, without taking more room. */
		margin-block: calc((1lh - 2.75rem) / 2);
		color: inherit;
		text-decoration: none;
		-webkit-tap-highlight-color: transparent;
	}
	.note,
	.days {
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	.drawing {
		position: relative;
		min-width: 0;
		overflow: hidden;
	}
	svg {
		display: block;
	}
	line {
		stroke: var(--hero-divider);
	}
	line.guide {
		stroke: var(--on-hero);
		stroke-width: 1.5;
		opacity: 0.6;
	}
	/* The drawing clips what is outside. */
	.drawing > :global([role='slider']:focus-visible) {
		outline-color: var(--on-hero);
		outline-offset: -3px;
	}
	polygon {
		fill: var(--hero-slot);
	}
	polyline {
		fill: none;
		stroke: var(--on-hero);
		stroke-width: 2.5;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	circle,
	text {
		fill: var(--on-hero);
	}
	text {
		font-size: var(--text-footnote);
		font-weight: 700;
		font-variant-numeric: tabular-nums;
	}
	/* The line is there before its days are known: nothing moves when they arrive. */
	.days {
		display: flex;
		min-height: 1lh;
		text-align: center;
	}
	.days span {
		flex: 1 1 0;
		min-width: 0;
	}
</style>
