<script lang="ts">
	import { resolve } from '$app/paths';
	import { m } from '#lib/paraglide/messages.js';
	import SubPage from '#lib/plans/SubPage.svelte';
	import { statPages } from '#lib/stats/pages.ts';
	import { RowCard } from '#lib/ui/index.ts';

	let { data } = $props();
</script>

{#if data.me}
	<SubPage me={data.me} vehicles={data.vehicles} title={m.stat_all_title()} parent="/">
		{#snippet content()}
			<div class="stack">
				{#each statPages as { path, icon, title, line } (path)}
					<RowCard {icon} label={title()} line={line()} href={resolve(path)} />
				{/each}
			</div>
		{/snippet}
	</SubPage>
{/if}
