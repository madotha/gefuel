<script lang="ts">
	import type { NextStop } from '#lib/api/client.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Notice, Sheet } from '#lib/ui/index.ts';

	/** Asked before deleting a stop without which the consumption would look too low: was it a real one? */
	interface Props {
		open: boolean;
		/** The stop that gets the mark "a stop before this one is missing". */
		next: NextStop;
		/** It was changed since the question was asked the first time. */
		again: boolean;
		returnFocus?: HTMLElement | null;
		onanswer: (onGap: 'just_delete' | NextStop) => void;
		oncancel: () => void;
	}

	let { open, next, again, returnFocus = null, onanswer, oncancel }: Props = $props();
</script>

<Sheet {open} title={m.gap_title()} closeLabel={m.action_close()} onclose={oncancel} {returnFocus}>
	{#if again}<Notice>{m.gap_again()}</Notice>{/if}
	<p>{m.gap_real()}</p>
	<Button variant="danger" size="large" onclick={() => onanswer(next)}>{m.gap_mark()}</Button>
	<Button variant="danger" size="large" onclick={() => onanswer('just_delete')}>
		{m.gap_just_delete()}
	</Button>
	<Button variant="tinted" size="large" onclick={oncancel}>{m.action_cancel()}</Button>
</Sheet>
