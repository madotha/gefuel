<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Notice } from '#lib/ui/index.ts';

	/** The one question about a stop that is not logged, wherever it comes from (trip A, or the vehicle's usual numbers). */
	interface Props {
		/** What suggests it. */
		text: string;
		/** The answer: "a stop before this one is missing". */
		marked: boolean;
	}

	let { text, marked = $bindable() }: Props = $props();
</script>

{#if marked}
	<p role="status">{m.stop_trip_marked()}</p>
{:else}
	<Notice tone="warning">
		{text}
		{m.trip_ask_missing()}
	</Notice>
{/if}
<!-- One button for both ways, so the focus stays on it. -->
<Button variant="tinted" onclick={() => (marked = !marked)}>
	{marked ? m.action_undo() : m.stop_trip_mark()}
</Button>

<style>
	p {
		margin-block: var(--space-2);
		font-size: var(--text-footnote);
		color: var(--text-secondary);
	}
</style>
