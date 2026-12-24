<script lang="ts">
	import { drawIn, fadeIn } from '#lib/motion/index.ts';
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
		/** The same in words, for screen readers: from, to, unit. */
		description: string;
	}

	let { icon, label, note, values, description }: Props = $props();

	const width = 326;
	const height = 46;
	const points = $derived(sparkline(values, width, height, 6));
	const line = $derived(points.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(' '));
	const last = $derived(points.at(-1));
</script>

<div class="card tile">
	<span class="top">
		<span class="label"><Icon name={icon} size={16} />{label}</span>
		<span class="note">{note}</span>
	</span>
	<svg role="img" aria-label={description} viewBox="0 0 {width} {height}">
		{#if last}
			<polygon points="{points[0].x},{height} {line} {last.x},{height}" {@attach fadeIn} />
			<polyline points={line} pathLength="1" {@attach drawIn} />
			<circle cx={last.x} cy={last.y} r="4.5" {@attach fadeIn} />
		{/if}
	</svg>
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
	.note {
		color: var(--text-secondary);
	}
	svg {
		display: block;
		width: 100%;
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
