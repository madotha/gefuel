<script lang="ts">
	import type { Reading } from './ChartPicker.svelte';

	/**
	 * What a chart shows, e.g. "last 6 stops"; while a point is chosen its day and value stand there instead. Above the drawing no finger
	 * covers them. All of them take their room from the start, so nothing moves.
	 */
	interface Props {
		note: string;
		readings: Reading[];
		at: number | null;
	}

	let { note, readings, at }: Props = $props();
</script>

<span class="texts">
	<span class={['note', { away: at !== null }]}>{note}</span>
	{#each readings as { day, value }, index (index)}
		<!-- Screen readers hear it from the chart itself. -->
		<span class={['reading', { away: at !== index }]} aria-hidden="true">
			<span>{day} ·</span> <strong>{value}</strong>
		</span>
	{/each}
</span>

<style>
	.texts {
		display: grid;
		min-width: 0;
	}
	.texts > * {
		grid-area: 1 / 1;
		min-width: 0;
	}
	/* The value stands still at the right while the finger moves. */
	.reading {
		justify-self: end;
		text-align: end;
		font-variant-numeric: tabular-nums;
	}
	.reading > * {
		display: inline-block;
	}
	strong {
		font-weight: 700;
	}
	.away {
		visibility: hidden;
	}
</style>
