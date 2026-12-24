<script lang="ts">
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, Sheet } from '#lib/ui/index.ts';
	import type { OutboxEntry } from './store.ts';

	/** Asked before a stop that is only on this device is thrown away. It is open while `page.state.discardWaiting` is set. */
	interface Props {
		entry: OutboxEntry;
		/** The user wants it gone; called when the question is closed. */
		ondiscard: () => void | Promise<void>;
	}

	let { entry, ondiscard }: Props = $props();

	function discard() {
		addEventListener('popstate', () => setTimeout(ondiscard), { once: true });
		history.back();
	}
</script>

<Sheet
	open={page.state.discardWaiting === true}
	title={m.waiting_discard_title()}
	closeLabel={m.action_close()}
	onclose={() => history.back()}
>
	<p>{entry.unanswered ? m.stop_discard_sent() : m.waiting_discard_text()}</p>
	<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
	<Button variant="tinted" onclick={() => history.back()}>{m.waiting_discard_stay()}</Button>
</Sheet>
