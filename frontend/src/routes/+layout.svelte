<script lang="ts">
	import '../app.css';
	import { invalidateAll } from '$app/navigation';
	import { redirectFor } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { startUpdateWatch } from '#lib/pwa/update.svelte.ts';
	import { Button, Notice, UpdateNotice } from '#lib/ui/index.ts';

	let { data, children } = $props();

	// The server could not tell who is signed in (offline, busy): say so instead of guessing.
	const problem = $derived(
		data.me === null && data.failure !== null && redirectFor(data.failure) === null
			? failureMessage(data.failure)
			: null
	);

	$effect(startUpdateWatch);

	$effect(() => {
		document.documentElement.lang = getLocale();
		document.title = data.instance?.instance_name ?? m.app_name();
	});
</script>

{#if problem}
	<div class="page">
		<Notice>{problem}</Notice>
		<Button onclick={() => invalidateAll()}>{m.action_retry()}</Button>
	</div>
{/if}
{@render children()}
<UpdateNotice />
