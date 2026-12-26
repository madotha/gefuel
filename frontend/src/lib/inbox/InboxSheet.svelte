<script lang="ts">
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { desktop, Sheet } from '#lib/ui/index.ts';
	import InboxList from './InboxList.svelte';

	/** The inbox on the desktop: at the right edge, beside the page, which stays usable. */
	const open = $derived(desktop.current && page.state.inbox === true);

	let bell = $state<HTMLElement | null>(null);
	$effect(() => {
		if (open) bell = document.querySelector<HTMLElement>('[data-inbox-bell]');
	});

	let closing = false;
	function close() {
		// Escape and a click at the same time must not go back twice.
		if (!open || closing) return;
		closing = true;
		addEventListener('popstate', () => (closing = false), { once: true });
		history.back();
	}
</script>

<Sheet
	{open}
	beside
	title={m.inbox_title()}
	closeLabel={m.action_close()}
	onclose={close}
	returnFocus={bell}
>
	<InboxList small />
</Sheet>
