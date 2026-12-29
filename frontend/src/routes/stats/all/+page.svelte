<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import SubPage from '#lib/plans/SubPage.svelte';
	import StatList from '#lib/stats/StatList.svelte';

	let { data } = $props();
</script>

{#if data.me}
	<SubPage me={data.me} vehicles={data.vehicles} title={m.stat_all_title()} parent="/">
		{#snippet content(vehicle)}<StatList {vehicle} />{/snippet}
	</SubPage>
{/if}
