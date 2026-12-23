<script lang="ts">
	import { page } from '$app/state';
	import History from '#lib/history/History.svelte';
	import { desktop } from '#lib/ui/index.ts';

	let { data, children } = $props();

	// On the desktop a stop is open beside the table; on the phone its page takes the place of the list.
	const list = $derived(desktop.current || page.route.id === '/history');
</script>

{#if list && data.me}
	<History me={data.me} vehicles={data.vehicles} offline={data.offline} />
{/if}
{@render children()}
