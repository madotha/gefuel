<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import Parts from '#lib/plans/Parts.svelte';
	import SubPage from '#lib/plans/SubPage.svelte';

	let { data } = $props();
</script>

{#if data.me}
	<SubPage me={data.me} vehicles={data.vehicles} title={m.parts_title()}>
		{#snippet content(vehicle)}<Parts {vehicle} />{/snippet}
	</SubPage>
{/if}
