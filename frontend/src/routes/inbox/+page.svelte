<script lang="ts">
	import InboxList from '#lib/inbox/InboxList.svelte';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { TopBar } from '#lib/ui/index.ts';

	let { data } = $props();

	// A push message opens it over any page.
	const back = backTo('/', { from: 'any' });
</script>

{#if data.me}
	<main class="page">
		<TopBar title={m.inbox_title()} onback={back} backLabel={m.action_back()} />
		<InboxList />
	</main>
{/if}
