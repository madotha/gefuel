<script lang="ts" module>
	import type { Reading } from './ChartPicker.svelte';

	/** A spot in the drawing: `place` from 0 (left) to 1 (right). */
	export interface Spot {
		place: number;
		value: number;
	}

	export interface Drawing {
		/** Round values from the bottom to the top edge, each with its name. */
		heights: { value: number; label: string }[];
		/** Names below it. */
		ticks: { place: number; label: string }[];
		/** What was measured, one by one. */
		points: Spot[];
		/** The line, in pieces: between two of them nothing was measured. */
		line: Spot[][];
		/** A dashed line across: a value to compare with. */
		level: number | null;
		/** What can be read, from left to right, and where in the drawing it stands. */
		marks: Spot[];
		readings: Reading[];
		/**
		 * A second line beside the first, for two prices: dotted with square marks, so the two differ by their shape and not by colour
		 * alone. `marks` has a place for every reading, null where the line has no value.
		 */
		second?: { points: Spot[]; line: Spot[][]; marks: (Spot | null)[] };
		/** The key as text; what is not drawn has none. */
		key: { point: string; line?: string; second?: string; level?: string };
		/** The chart in one sentence, for screen readers. */
		spoken: string;
	}
</script>

<script lang="ts">
	import { drawIn, fadeIn } from '#lib/motion/index.ts';
	import ChartNote from './ChartNote.svelte';
	import ChartPicker from './ChartPicker.svelte';
	import { desktop } from './desktop.svelte.ts';

	/**
	 * Points and a line through them, on a card. A finger, the mouse or the arrow keys read one mark in the line of the title. All that
	 * decides something is in the drawing, which the page makes.
	 */
	interface Props {
		label: string;
		/** Beside the label while nothing is read. */
		note: string;
		/** `most`: so many names have room below it. */
		draw: (most: number) => Drawing;
	}

	let { label, note, draw }: Props = $props();

	/** In real pixels, so lines and points keep their size whatever the window has. */
	let width = $state(0);
	/** Follows the size of the text: larger names need more room. */
	let line = $state(0);
	const height = $derived(desktop.current ? 224 : 168);
	const drawing = $derived(
		draw(width === 0 || line === 0 ? 4 : Math.max(2, Math.floor(width / (line * 3.4))))
	);
	const readings = $derived(drawing.readings);

	const PAD = 8;
	const low = $derived(drawing.heights[0].value);
	const high = $derived(drawing.heights[drawing.heights.length - 1].value);
	const x = (place: number) => PAD + place * Math.max(0, width - 2 * PAD);
	const y = (value: number) => PAD + (1 - (value - low) / (high - low)) * (height - 2 * PAD);
	/** A mean that stands alone is a short dash: a line needs two. */
	const path = (piece: Spot[]) =>
		piece.length === 1
			? `M${(x(piece[0].place) - 5).toFixed(1)} ${y(piece[0].value).toFixed(1)}h10`
			: `M${piece.map((spot) => `${x(spot.place).toFixed(1)} ${y(spot.value).toFixed(1)}`).join('L')}`;

	let chosen = $state<number | null>(null);
	/** There may be fewer marks after a refresh. */
	const at = $derived(chosen !== null && chosen < readings.length ? chosen : null);
	const touched = $derived(at === null ? undefined : drawing.marks[at]);
	const touchedSecond = $derived(
		at === null ? undefined : (drawing.second?.marks[at] ?? undefined)
	);
	/** Many points are smaller, so they do not grow together. */
	const size = $derived(drawing.points.length * 9 > width ? 2.25 : 3.5);
</script>

<div class="chart">
	<div class="top">
		<h2>{label}</h2>
		<span class="note"><ChartNote {note} {readings} {at} /></span>
	</div>
	<div class="plot">
		<div class="scale" aria-hidden="true">
			{#each drawing.heights as { value, label: name } (value)}
				<span class="room">{name}</span>
				<span class="name" style:top="{y(value)}px">{name}</span>
			{/each}
		</div>
		<div class="drawing" bind:clientWidth={width}>
			<svg role="img" aria-label={drawing.spoken} {width} {height}>
				{#each drawing.heights as { value } (value)}
					<line x1="0" x2={width} y1={y(value)} y2={y(value)} />
				{/each}
				{#if touched}
					<line class="guide" x1={x(touched.place)} x2={x(touched.place)} y1="0" y2={height} />
				{/if}
				{#if width > 0}
					<g {@attach fadeIn}>
						{#if drawing.level !== null}
							<line class="level" x1="0" x2={width} y1={y(drawing.level)} y2={y(drawing.level)} />
						{/if}
						{#each drawing.points as { place, value }, index (index)}
							<circle cx={x(place)} cy={y(value)} r={size} />
						{/each}
					</g>
					{#each drawing.line as piece, index (index)}
						<path d={path(piece)} pathLength="1" {@attach drawIn} />
					{/each}
					{#if drawing.second}
						<g {@attach fadeIn}>
							{#each drawing.second.line as piece, index (index)}
								<path class="second" d={path(piece)} />
							{/each}
							{#each drawing.second.points as { place, value }, index (index)}
								<rect
									class="second"
									x={x(place) - size}
									y={y(value) - size}
									width={2 * size}
									height={2 * size}
								/>
							{/each}
						</g>
					{/if}
					{#if touchedSecond}
						<rect
							class="touched"
							x={x(touchedSecond.place) - 6}
							y={y(touchedSecond.value) - 6}
							width="12"
							height="12"
						/>
					{/if}
					{#if touched}
						<circle class="touched" cx={x(touched.place)} cy={y(touched.value)} r="6.5" />
					{/if}
				{/if}
			</svg>
			{#if width > 0 && readings.length > 0}
				<ChartPicker
					{label}
					{readings}
					places={drawing.marks.map(({ place }) => x(place) / width)}
					bind:at={() => at, (next) => (chosen = next)}
				/>
			{/if}
		</div>
		<div class="ticks" aria-hidden="true" bind:clientHeight={line}>
			&nbsp;
			{#each drawing.ticks as { place, label: name } (place)}
				<span
					class={{ first: place < 0.04, last: place > 0.96 }}
					style:left="{width === 0 ? 0 : (x(place) / width) * 100}%"
				>
					{name}
				</span>
			{/each}
		</div>
	</div>
	<!-- The sentence of the drawing says it for screen readers. -->
	<p class="key" aria-hidden="true">
		<span>
			<svg width="12" height="12"><circle cx="6" cy="6" r="3.5" /></svg>{drawing.key.point}
		</span>
		{#if drawing.key.line}
			<span><svg width="20" height="12"><path d="M2 6h16" /></svg>{drawing.key.line}</span>
		{/if}
		{#if drawing.key.second}
			<span>
				<svg width="24" height="12">
					<path class="second" d="M2 6h20" /><rect
						class="second"
						x="9"
						y="3"
						width="6"
						height="6"
					/>
				</svg>
				{drawing.key.second}
			</span>
		{/if}
		{#if drawing.key.level}
			<span>
				<svg width="22" height="12"><line class="level" x1="0" x2="22" y1="6" y2="6" /></svg>
				{drawing.key.level}
			</span>
		{/if}
	</p>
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
	h2 {
		margin: 0;
		color: var(--accent-text);
		font-size: var(--text-callout);
		font-weight: 700;
	}
	.note {
		margin-inline-start: auto;
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.note :global(.texts > .note) {
		justify-self: end;
	}
	.plot {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		column-gap: var(--space-2);
	}
	.scale,
	.ticks {
		position: relative;
		color: var(--text-secondary);
		font-size: var(--text-caption);
		font-variant-numeric: tabular-nums;
	}
	/* The longest name makes the room, the names themselves stand at their lines. */
	.room {
		display: block;
		height: 0;
		visibility: hidden;
	}
	.name {
		position: absolute;
		inset-inline-end: 0;
		transform: translateY(-50%);
	}
	.drawing {
		position: relative;
		min-width: 0;
		overflow: hidden;
	}
	.ticks {
		grid-column: 2;
		min-width: 0;
	}
	.ticks span {
		position: absolute;
		top: 0;
		white-space: nowrap;
		transform: translateX(-50%);
	}
	.ticks .first {
		transform: none;
	}
	.ticks .last {
		transform: translateX(-100%);
	}
	svg {
		display: block;
	}
	line {
		stroke: var(--separator);
	}
	.guide {
		stroke: var(--text-secondary);
		stroke-width: 1.5;
	}
	.level {
		stroke: var(--outline);
		stroke-width: 1.5;
		stroke-dasharray: 4 4;
	}
	circle {
		fill: var(--bar-other);
		stroke: var(--accent);
		stroke-width: 1;
	}
	.touched {
		fill: var(--accent);
		stroke: var(--surface);
		stroke-width: 2;
	}
	/* Dots instead of a dash: the dashed line is for the span before. */
	path.second {
		stroke-width: 3;
		stroke-dasharray: 0.1 6;
	}
	rect.second {
		fill: var(--accent);
		stroke: none;
	}
	path {
		fill: none;
		stroke: var(--accent);
		stroke-width: 2.5;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.key {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1) var(--space-4);
		color: var(--text-secondary);
		font-size: var(--text-footnote);
	}
	.key span {
		display: inline-flex;
		align-items: center;
		gap: 0.375rem;
	}
	.key svg {
		flex: none;
	}
	/* The drawing clips what is outside. */
	.drawing > :global([role='slider']:focus-visible) {
		outline-offset: -3px;
	}
	@media (forced-colors: active) {
		line {
			stroke: GrayText;
		}
		circle,
		.touched,
		rect.second {
			fill: CanvasText;
			stroke: Canvas;
		}
		path {
			stroke: CanvasText;
		}
	}
</style>
