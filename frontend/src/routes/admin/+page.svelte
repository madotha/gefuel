<script lang="ts">
	import { resolve } from '$app/paths';
	import InsecureNotice from '#lib/admin/InsecureNotice.svelte';
	import { adminSections } from '#lib/admin/sections.ts';
	import Users from '#lib/admin/Users.svelte';
	import { backTo } from '#lib/nav.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Cell, desktop, ListGroup, TopBar } from '#lib/ui/index.ts';

	/** On the phone the list of the administration's pages; on the desktop that list is beside them, and this is the first one. */
	let { data } = $props();

	const back = backTo('/more');
</script>

{#if desktop.current}
	<Users me={data.me} />
{:else}
	<main class="page">
		<TopBar title={m.admin_title()} onback={back} backLabel={m.action_back()} />
		<InsecureNotice />
		<ListGroup>
			{#each adminSections as { path, icon, title } (path)}
				<Cell {icon} label={title()} href={resolve(path)} />
			{/each}
		</ListGroup>
	</main>
{/if}
