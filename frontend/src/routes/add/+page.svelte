<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { addKindOf, openAddOver } from '#lib/stops/adding.svelte.ts';

	let { data } = $props();

	// The form is a sheet over a page. Opened by its address there is none yet: the dashboard.
	onMount(() => {
		// Without a vehicle the dashboard says what to do.
		const open = data.vehicles?.length !== 0;
		const kind = addKindOf(page.url);
		const load = () => goto(resolve('/'), { replace: true });
		void (open ? openAddOver(load, kind) : load());
	});
</script>
