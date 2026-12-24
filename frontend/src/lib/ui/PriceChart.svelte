<script lang="ts">
	import { drawIn, fadeIn } from '#lib/motion/index.ts';
	import { sparkline } from './sparkline.ts';

	interface Props {
		label: string;
		/** What the line shows, e.g. "last 6 stops". */
		note: string;
		/** Oldest first, each with the day below it. */
		points: { value: number; day: string }[];
		/** The newest value, formatted: written next to its point. */
		latest: string;
		/** The same in words, for screen readers. */
		description: string;
	}

	let { label, note, points, latest, description }: Props = $props();

	const HEIGHT = 130;
	const PAD = 12;
	/** Drawn in real pixels, so lines and points keep their size whatever the window has. */
	let width = $state(0);
	const line = $derived(
		width === 0
			? []
			: sparkline(
					points.map(({ value }) => value),
					width,
					HEIGHT,
					PAD
				).map(({ y }, index) => ({
					// In the middle of the column of its day.
					x: ((index + 0.5) * width) / points.length,
					y
				}))
	);
	const path = $derived(line.map(({ x, y }) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' '));
	const last = $derived(line.at(-1));
</script>

<!-- On the teal card only: white on the accent surface. -->
<div class="chart">
	<div class="top">
		<span class="label">{label}</span>
		<span class="note">{note}</span>
	</div>
	<div class="drawing" bind:clientWidth={width}>
		<svg role="img" aria-label={description} {width} height={HEIGHT}>
			{#each [1, HEIGHT / 2, HEIGHT - 1] as y (y)}
				<line x1="0" x2={width} y1={y} y2={y} />
			{/each}
			{#if last}
				<polygon points="{line[0].x},{HEIGHT} {path} {last.x},{HEIGHT}" {@attach fadeIn} />
				<polyline points={path} pathLength="1" {@attach drawIn} />
				<g {@attach fadeIn}>
					{#each line as { x, y } (x)}<circle cx={x} cy={y} r="4" />{/each}
					<!-- Below the point when it stands at the top. -->
					<text x={last.x} y={last.y < 30 ? last.y + 22 : last.y - 12} text-anchor="middle">
						{latest}
					</text>
				</g>
			{/if}
		</svg>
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
	.note,
	.days {
		font-size: var(--text-footnote);
		font-weight: 600;
	}
	.drawing {
		min-width: 0;
		overflow: hidden;
	}
	svg {
		display: block;
	}
	line {
		stroke: var(--hero-divider);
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
