<script lang="ts" module>
	import type { Reading } from './ChartPicker.svelte';

	export interface Bar {
		/** Below the bar. */
		name: string;
		/** One or two amounts, from the bottom up. */
		parts: number[];
		/** The amount is not known, which is not 0: a dash in place of the bar. */
		gap?: boolean;
		/** Null: nothing to read there yet; such bars come last. */
		reading: Reading | null;
	}
</script>

<script lang="ts">
	import ChartNote from './ChartNote.svelte';
	import ChartPicker from './ChartPicker.svelte';

	/**
	 * Amounts side by side, of one or of two parts. A finger, the mouse or the arrow keys read one of them in the line of the title; without
	 * that it is the last one. A bar of one part may go below zero: then it hangs from the line.
	 */
	interface Props {
		label: string;
		bars: Bar[];
	}

	let { label, bars }: Props = $props();

	const LEAST_BELOW = 0.05;

	const id = $props.id();
	const readings = $derived(bars.flatMap(({ reading }) => (reading ? [reading] : [])));
	const places = $derived(readings.map((_, index) => (index + 0.5) / bars.length));
	const sums = $derived(bars.map(({ parts }) => parts.reduce((sum, part) => sum + part, 0)));
	const most = $derived(Math.max(0, ...sums));
	/** Some room for a bar below zero, however small it is beside the others: it must not look like one above. */
	const lowest = $derived(Math.min(...sums) < 0 ? Math.min(most * -LEAST_BELOW, ...sums) : 0);
	const range = $derived(most - lowest);
	const height = (part: number) => (range > 0 ? (Math.abs(part) / range) * 100 : 0);
	/** What lies below a bar: nothing, or the room for those below zero. */
	const below = (sum: number) => height(Math.min(0, sum) - lowest);

	let chosen = $state<number | null>(null);
	/** There may be fewer bars after a refresh. */
	const touched = $derived(chosen !== null && chosen < readings.length ? chosen : null);
	const at = $derived(touched ?? readings.length - 1);
</script>

<div class="chart">
	<div class="top">
		<h2 id="{id}-label">{label}</h2>
		<span class="note"><ChartNote note="" {readings} {at} /></span>
	</div>
	<!-- The slider above the bars says every one of them. -->
	<div class="drawing">
		<div class={['bars', { sunk: lowest < 0 }]} aria-hidden="true">
			{#if lowest < 0}<div class="zero" style:bottom="{below(0)}%"></div>{/if}
			{#each bars as { parts, gap }, index (index)}
				<div class={['bar', { chosen: index === at }]}>
					{#if gap}<span class="gap">–</span>{/if}
					{#each parts.toReversed() as part, place (place)}
						{#if part !== 0}
							<i class={{ second: parts.length > 1 && place === 0 }} style:height="{height(part)}%"
							></i>
						{/if}
					{/each}
					{#if below(sums[index]) > 0}
						<div class="below" style:height="{below(sums[index])}%"></div>
					{/if}
				</div>
			{/each}
		</div>
		{#if readings.length > 0}
			<ChartPicker {label} {readings} {places} bind:at={() => touched, (next) => (chosen = next)} />
		{/if}
	</div>
	<div class="names" aria-hidden="true">
		{#each bars as { name }, index (index)}
			<span class={{ chosen: index === at }}>{name}</span>
		{/each}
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
		align-items: center;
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
	.drawing {
		position: relative;
	}
	.bars,
	.names {
		display: flex;
	}
	.bars {
		height: 7.5rem;
		border-bottom: 1px solid var(--outline);
	}
	.bar {
		display: flex;
		flex: 1 1 0;
		flex-direction: column;
		justify-content: flex-end;
		align-items: center;
		gap: 2px;
		min-width: 0;
	}
	/* Each amount is as high as its share; the gap between two of them must not push the bar out of the drawing. */
	i {
		display: block;
		flex: 0 1 auto;
		width: calc(100% - 4px);
		max-width: 2rem;
		min-height: 2px;
		border-radius: 3px;
		background: var(--bar-fuel);
	}
	.second {
		background: var(--bar-other);
	}
	.gap {
		color: var(--text-secondary);
		font-weight: 600;
	}
	/* The gap of the column stands in its height already. */
	.below {
		flex: none;
		margin-top: -2px;
	}
	/* The line to read from is the one at zero then. */
	.sunk {
		border-bottom-color: transparent;
	}
	.zero {
		position: absolute;
		inset-inline: 0;
		border-top: 1px solid var(--outline);
	}
	.bar.chosen {
		border-radius: var(--space-1) var(--space-1) 0 0;
		background: var(--tint);
	}
	.names span {
		flex: 1 1 0;
		min-width: 0;
		overflow: hidden;
		color: var(--text-secondary);
		font-size: var(--text-caption);
		font-weight: 600;
		text-align: center;
	}
	/* Not by its colour alone: the chosen month has its line below the name. */
	.names .chosen {
		color: var(--text);
		font-weight: 700;
		text-decoration: underline;
		text-decoration-thickness: 2px;
		text-underline-offset: 0.2em;
	}
	@media (forced-colors: active) {
		i {
			background: CanvasText;
			forced-color-adjust: none;
		}
		.second {
			background: GrayText;
		}
	}
</style>
