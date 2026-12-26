<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { page } from '$app/state';
	import { pushState } from '#lib/step.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Sheet } from '#lib/ui/index.ts';
	import { batch, type GapAnswer } from './batch.svelte.ts';
	import { stopsOf } from './entry.ts';
	import { selection } from './selection.svelte.ts';
	import StationSheet from './StationSheet.svelte';

	/**
	 * What is asked about the selected entries: the question before deleting, and the station. Each is a step in the browser's
	 * history, so "Back" closes it.
	 */
	interface Props {
		vehicleId: string;
	}

	let { vehicleId }: Props = $props();

	let opener = $state<HTMLElement | null>(null);
	/** What happens once the sheet is closed; closed any other way it is "cancel". */
	let then: (() => void) | null = null;
	let shown: 'gap' | 'station' | undefined;
	let closing = false;

	export function chooseStation(): void {
		opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
		pushState('', { ...page.state, selection: 'station' });
	}

	$effect(() => {
		if (batch.question === null) return;
		untrack(() => {
			opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
			pushState('', { ...page.state, selection: 'gap' });
		});
	});

	$effect(() => {
		const now = page.state.selection;
		untrack(() => {
			const before = shown;
			shown = now;
			if (now !== undefined || before === undefined) return;
			const next = then;
			then = null;
			closing = false;
			if (next) next();
			else if (before === 'gap') batch.answer(null);
		});
	});
	// Left some other way, with the question open.
	onDestroy(() => {
		if (shown === 'gap') batch.answer(null);
	});

	function close(next: (() => void) | null = null) {
		// Escape and a click at the same time must not go back twice.
		if (closing) return;
		closing = true;
		then = next;
		history.back();
	}

	const answer = (choice: GapAnswer) => close(() => batch.answer(choice));
	const one = $derived(batch.question?.count === 1);
</script>

<Sheet
	open={page.state.selection === 'gap' && batch.question !== null}
	title={one ? m.gap_title() : m.gaps_title()}
	closeLabel={m.action_close()}
	onclose={() => close()}
	returnFocus={opener}
>
	<p>{one ? m.gap_real() : m.gaps_real()}</p>
	<Button variant="danger" size="large" onclick={() => answer('mark')}>
		{one ? m.gap_mark() : m.gaps_mark()}
	</Button>
	<Button variant="danger" size="large" onclick={() => answer('just_delete')}>
		{m.gap_just_delete()}
	</Button>
	<Button variant="tinted" size="large" onclick={() => close()}>{m.action_cancel()}</Button>
	{#if !one}<p class="some">{m.gaps_some()}</p>{/if}
</Sheet>
<StationSheet
	open={page.state.selection === 'station' && selection.size > 0}
	{vehicleId}
	stops={stopsOf(selection.entries)}
	returnFocus={opener}
	onset={(station) => close(() => void batch.setStation(vehicleId, selection.entries, station))}
	oncancel={() => close()}
/>

<style>
	.some {
		color: var(--text-secondary);
		font-size: var(--text-callout);
	}
</style>
