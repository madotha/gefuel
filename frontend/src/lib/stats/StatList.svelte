<script lang="ts">
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, failureOf, type Vehicle } from '#lib/api/client.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { savedStat, saveStat, unreachable } from '#lib/offline/cache.ts';
	import { RowCard } from '#lib/ui/index.ts';
	import { statPages } from './pages.ts';

	/**
	 * All statistics of a vehicle. One that never had a discount or a difference is not offered the savings: whether it had is in the answer
	 * of that page. Until that is known, and when it cannot be known, the row is not there.
	 */
	let { vehicle }: { vehicle: Vehicle } = $props();

	const PATH = '/stats/savings';
	let savings = $state(false);
	const shown = $derived(statPages.filter(({ path }) => path !== PATH || savings));

	onMount(async () => {
		const user = page.data.me?.id as string | undefined;
		try {
			const answer = await api.stat(vehicle.id, 'savings', localDate(), '12m');
			savings = answer.possible;
			if (user !== undefined) void saveStat(user, vehicle.id, 'savings', '12m', answer);
		} catch (caught) {
			// A server that does not have this page yet has none to offer.
			if (user === undefined || !unreachable(failureOf(caught))) return;
			savings = (await savedStat(user, vehicle.id, 'savings', '12m'))?.answer.possible ?? false;
		}
	});
</script>

<div class="stack">
	{#each shown as { path, icon, title, line } (path)}
		<RowCard {icon} label={title()} line={line()} href={resolve(path)} />
	{/each}
</div>
