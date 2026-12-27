<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, failureOf } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button, LanguageSwitch, Logo, Notice } from '#lib/ui/index.ts';

	/**
	 * Where the link in a mail leads, also for somebody who is not signed in: it ends the reminders to that address, after a tap. It shows
	 * nothing of the account and says the same whatever the link is.
	 */
	let token = $state('');
	let busy = $state(false);
	let done = $state(false);
	let message = $state('');

	onMount(() => {
		// In the fragment, which no server sees; taken out of the address bar and the history.
		token = window.location.hash.slice(1);
		if (token) history.replaceState(history.state, '', resolve('/unsubscribe'));
	});

	async function end() {
		busy = true;
		message = '';
		try {
			await api.unsubscribe(token);
			done = true;
		} catch (caught) {
			message = failureMessage(failureOf(caught));
		} finally {
			busy = false;
		}
	}
</script>

<main class="page">
	<div class="brand"><Logo size={64} /></div>
	<h1 class="page-title">{m.unsubscribe_title()}</h1>
	{#if done}
		<Notice tone="info">{m.unsubscribe_done()}</Notice>
	{:else}
		<p class="page-intro">{token ? m.unsubscribe_text() : m.unsubscribe_no_token()}</p>
		{#if message}<Notice>{message}</Notice>{/if}
		{#if token}<div>
				<Button disabled={busy} onclick={end}>{m.unsubscribe_button()}</Button>
			</div>{/if}
	{/if}
	<LanguageSwitch />
</main>
