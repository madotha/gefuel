<script lang="ts" module>
	import type { Reading } from './ChartPicker.svelte';

	export interface Bar {
		/** Below the bar. */
		name: string;
		/** One or two amounts, from the bottom up. */
		parts: number[];
		/** Null: nothing to read there yet; such bars come last. */
		reading: Reading | null;
	}
</script>

<script lang="ts">
	import ChartNote from './ChartNote.svelte';
	import ChartPicker from './ChartPicker.svelte';

	/**
	 * Amounts side by side, of one or of two parts. A finger, the mouse or the arrow keys read one of them in the line of the title; without
	 * that it is the last one.
	 */
	interface Props {
		label: string;
		bars: Bar[];
	}

	let { label, bars }: Props = $props();

	const id = $props.id();
	const readings = $derived(bars.flatMap(({ reading }) => (reading ? [reading] : [])));
	const places = $derived(readings.map((_, index) => (index + 0.5) / bars.length));
	const most = $derived(
		Math.max(...bars.map(({ parts }) => parts.reduce((sum, part) => sum + part, 0)))
	);
	const height = (part: number) => (most > 0 ? (part / most) * 100 : 0);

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
		<div class="bars" aria-hidden="true">
			{#each bars as { parts }, index (index)}
				<div class={['bar', { chosen: index === at }]}>
					{#each parts.toReversed() as part, place (place)}
						{#if part > 0}
							<i class={{ second: parts.length > 1 && place === 0 }} style:height="{height(part)}%"
							></i>
						{/if}
					{/each}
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
